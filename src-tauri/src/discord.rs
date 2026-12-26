// Discord のプロフィールの「プレイ中」に、解いている問題と言語を出す（D-303）。通常版だけ。
// IDE は通信しない。同じ Mac で動いている Discord のアプリに、`$TMPDIR/discord-ipc-<番号>`（Unix ソケット）で渡し、
// Discord がそれをプロフィールに出す。渡すのは、表示の文・言語・数え始めの時刻・プロセス番号だけ。
// 設定（settings.json の discord.enabled）がオンの間だけつなぐ。切ると、Discord が表示を消す
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Runtime};

use crate::language::Language;
use crate::problem::ProblemId;
use crate::storage::DiscordSettings;

// Discord の Developer Portal で作ったアプリの Application ID（公開してよい番号）
const CLIENT_ID: &str = "1586209142232842262";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

// Discord から届く 1 つの電文の上限
const MAX_FRAME: usize = 64 * 1024;
// 返事を待つ時間
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
// 続けて送るときの間隔（タブを次々に切り替えても、送るのは最後のものだけになる）
const SEND_INTERVAL: Duration = Duration::from_secs(4);
// Discord が起動していないときに試し直す間隔と、つながっているかを確かめる間隔
const CHECK_INTERVAL: Duration = Duration::from_secs(15);

// 画面に出す状態
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    // 設定がオフ
    Off,
    // Discord につなごうとしている（起動していない間も）
    Waiting,
    Connected,
    // Discord に断られた・返事が読めない。間を空けて試し直す
    Failed { message: String },
}

// プロフィールに出す文（1 行目・2 行目）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    details: String,
    state: Option<String>,
}

// 出す文を作る。設定がオフなら None。問題を出さない設定なら、どの問題かを書かない
pub fn shown(
    settings: DiscordSettings,
    problem: Option<&ProblemId>,
    language: Option<Language>,
) -> Option<Shown> {
    if !settings.enabled {
        return None;
    }
    let details = match problem {
        Some(problem) if settings.show_problem => format!("{} を解いています", name(problem)),
        Some(_) => "問題を解いています".to_string(),
        None => "コードを書いています".to_string(),
    };
    Some(Shown {
        details,
        state: language.map(|language| language.label().to_string()),
    })
}

// 例：abc452・abc452_d → 「ABC452 D」。コンテストと問題の ID の前が違う（ARC と同時開催の ABC など）ときも、
// 問題の ID の最後の部分だけを使う
fn name(problem: &ProblemId) -> String {
    let letter = problem
        .task
        .rsplit_once('_')
        .map_or(problem.task.as_str(), |(_, letter)| letter);
    format!("{} {}", problem.contest, letter).to_uppercase()
}

// ---- 電文 ----

// 1 つの電文：種類と長さ（どちらも 4 バイトのリトルエンディアン）のあとに JSON
fn frame(op: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + body.len());
    bytes.extend(op.to_le_bytes());
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend(body);
    bytes
}

// buffer の先頭に 1 つ分がそろっていれば取り出す
fn take_frame(buffer: &mut Vec<u8>) -> Result<Option<(u32, Vec<u8>)>, String> {
    if buffer.len() < 8 {
        return Ok(None);
    }
    let number = |at: usize| {
        u32::from_le_bytes([buffer[at], buffer[at + 1], buffer[at + 2], buffer[at + 3]])
    };
    let (op, length) = (number(0), number(4) as usize);
    if length > MAX_FRAME {
        return Err("Discord の返事を読めません".to_string());
    }
    if buffer.len() < 8 + length {
        return Ok(None);
    }
    let body = buffer[8..8 + length].to_vec();
    buffer.drain(..8 + length);
    Ok(Some((op, body)))
}

fn activity(shown: &Shown, started: u64, nonce: u64) -> Value {
    let mut activity = json!({
        "details": shown.details,
        "timestamps": { "start": started },
        "instance": false,
    });
    if let Some(state) = &shown.state {
        activity["state"] = json!(state);
    }
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity },
        "nonce": nonce.to_string(),
    })
}

// ---- 接続 ----

enum Problem {
    // Discord が起動していない・終わった
    Gone,
    // Discord が断った・返事が読めない
    Refused(String),
}

impl From<std::io::Error> for Problem {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::WouldBlock | ErrorKind::TimedOut => {
                Problem::Refused("Discord の返事がありません".to_string())
            }
            _ => Problem::Gone,
        }
    }
}

struct Connection {
    stream: UnixStream,
    buffer: Vec<u8>,
    nonce: u64,
}

impl Connection {
    fn open(dir: &Path, client_id: &str) -> Result<Self, Problem> {
        let stream = (0..10)
            .find_map(|n| UnixStream::connect(dir.join(format!("discord-ipc-{n}"))).ok())
            .ok_or(Problem::Gone)?;
        stream.set_read_timeout(Some(REPLY_TIMEOUT))?;
        stream.set_write_timeout(Some(REPLY_TIMEOUT))?;
        let mut connection = Connection {
            stream,
            buffer: Vec::new(),
            nonce: 0,
        };
        let hello = json!({ "v": 1, "client_id": client_id }).to_string();
        connection
            .stream
            .write_all(&frame(OP_HANDSHAKE, hello.as_bytes()))?;
        connection.wait_for(|reply| reply["evt"] == "READY")?;
        Ok(connection)
    }

    fn show(&mut self, shown: &Shown, started: u64) -> Result<(), Problem> {
        self.nonce += 1;
        let nonce = self.nonce.to_string();
        let body = activity(shown, started, self.nonce).to_string();
        self.stream.write_all(&frame(OP_FRAME, body.as_bytes()))?;
        self.wait_for(|reply| reply["nonce"] == nonce.as_str())
    }

    // 待っている返事が来るまで読む。誤りの返事なら、その理由を返す
    fn wait_for(&mut self, wanted: impl Fn(&Value) -> bool) -> Result<(), Problem> {
        let deadline = Instant::now() + REPLY_TIMEOUT;
        loop {
            while let Some(reply) = self.next_reply()? {
                if reply["evt"] == "ERROR" {
                    return Err(Problem::Refused(reason(&reply["data"])));
                }
                if wanted(&reply) {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline {
                return Err(std::io::Error::from(ErrorKind::TimedOut).into());
            }
            self.read_more()?;
        }
    }

    // 読んである分から、次の返事を取り出す。PING には答え、CLOSE なら誤りにする
    fn next_reply(&mut self) -> Result<Option<Value>, Problem> {
        while let Some((op, body)) = take_frame(&mut self.buffer).map_err(Problem::Refused)? {
            match op {
                OP_PING => self.stream.write_all(&frame(OP_PONG, &body))?,
                OP_CLOSE => {
                    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
                    return Err(Problem::Refused(reason(&body)));
                }
                OP_FRAME => {
                    return serde_json::from_slice(&body)
                        .map(Some)
                        .map_err(|_| Problem::Refused("Discord の返事を読めません".to_string()));
                }
                _ => {}
            }
        }
        Ok(None)
    }

    fn read_more(&mut self) -> Result<(), Problem> {
        let mut chunk = [0; 4096];
        match self.stream.read(&mut chunk)? {
            0 => Err(Problem::Gone),
            n => {
                self.buffer.extend(&chunk[..n]);
                Ok(())
            }
        }
    }

    // まだつながっているか。届いているものを、待たずに読む
    fn check(&mut self) -> Result<(), Problem> {
        self.stream.set_nonblocking(true)?;
        let read = loop {
            let mut chunk = [0; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => break Err(Problem::Gone),
                Ok(n) => self.buffer.extend(&chunk[..n]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break Ok(()),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => break Err(Problem::Gone),
            }
            if self.buffer.len() > 2 * MAX_FRAME {
                break Err(Problem::Refused("Discord の返事を読めません".to_string()));
            }
        };
        self.stream.set_nonblocking(false)?;
        // 相手が閉じる前に理由（CLOSE）を送っていれば、それを使う
        while self.next_reply()?.is_some() {}
        read
    }
}

fn reason(data: &Value) -> String {
    let message = data["message"].as_str().unwrap_or("理由は分かりません");
    let message: String = message.chars().take(200).collect();
    match data["code"].as_i64() {
        Some(code) => format!("Discord に断られました：{message}（{code}）"),
        None => format!("Discord に断られました：{message}"),
    }
}

// ---- 動かす ----

struct Shared {
    wanted: Mutex<Option<Shown>>,
    changed: Condvar,
}

// 出す文が変わるのを待って渡し続ける。状態が変わるたびに report を呼ぶ
fn work(shared: &Shared, dir: &Path, client_id: &str, started: u64, report: impl Fn(Status)) {
    let mut last = None;
    let mut report = move |status: Status| {
        if last.as_ref() != Some(&status) {
            last = Some(status.clone());
            report(status);
        }
    };
    let mut connection: Option<Connection> = None;
    let mut sent: Option<Shown> = None;
    let mut sent_at: Option<Instant> = None;
    // 最後に見た「出したい文」と、次に確かめるまでの時間（None なら、変わるまで待つ）
    let mut seen: Option<Option<Shown>> = None;
    let mut wait: Option<Duration> = Some(Duration::ZERO);
    loop {
        let wanted = {
            let Ok(guard) = shared.wanted.lock() else {
                return;
            };
            // 前に見たときから変わっていれば待たない。オフにしたときは、送る間隔を待たずにすぐ切る
            let same = |now: &mut Option<Shown>| seen.as_ref() == Some(&*now);
            let guard = match wait {
                Some(time) => match shared.changed.wait_timeout_while(guard, time, same) {
                    Ok((guard, _)) => guard,
                    Err(_) => return,
                },
                None => match shared.changed.wait_while(guard, same) {
                    Ok(guard) => guard,
                    Err(_) => return,
                },
            };
            guard.clone()
        };
        seen = Some(wanted.clone());
        let Some(wanted) = wanted else {
            connection = None;
            sent = None;
            report(Status::Off);
            wait = None;
            continue;
        };
        let result = (|| {
            if connection.is_none() {
                report(Status::Waiting);
                sent = None;
                connection = Some(Connection::open(dir, client_id)?);
            }
            let Some(open) = connection.as_mut() else {
                return Err(Problem::Gone);
            };
            if sent.as_ref() == Some(&wanted) {
                open.check()?;
                return Ok(CHECK_INTERVAL);
            }
            if let Some(left) = sent_at.and_then(|at| SEND_INTERVAL.checked_sub(at.elapsed()))
                && !left.is_zero()
            {
                return Ok(left);
            }
            sent_at = Some(Instant::now());
            open.show(&wanted, started)?;
            sent = Some(wanted);
            Ok(CHECK_INTERVAL)
        })();
        wait = Some(match result {
            Ok(time) => {
                if sent.is_some() {
                    report(Status::Connected);
                }
                time
            }
            Err(problem) => {
                connection = None;
                report(match problem {
                    Problem::Gone => Status::Waiting,
                    Problem::Refused(message) => Status::Failed { message },
                });
                CHECK_INTERVAL
            }
        });
    }
}

// 出す文を変える（None なら消して切る）。初めてオンになったときに、渡すスレッドを 1 つ立てる
pub fn set<R: Runtime>(app: &AppHandle<R>, shown: Option<Shown>) {
    static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
    if shown.is_none() && SHARED.get().is_none() {
        let _ = app.emit("discord-status", Status::Off);
        return;
    }
    let shared = SHARED.get_or_init(|| {
        let shared = Arc::new(Shared {
            wanted: Mutex::new(None),
            changed: Condvar::new(),
        });
        let (worker, app) = (shared.clone(), app.clone());
        // Discord に出る経過時間は、IDE を開いてから初めてオンになったときから数える
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        std::thread::spawn(move || {
            work(
                &worker,
                &std::env::temp_dir(),
                CLIENT_ID,
                started,
                |status| {
                    let _ = app.emit("discord-status", status);
                },
            );
        });
        shared
    });
    if let Ok(mut wanted) = shared.wanted.lock() {
        *wanted = shown;
        shared.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::mpsc;

    // Discord の代わりに待ち受けるフォルダ（ソケットのパスは短くないと作れない）
    struct Fake(PathBuf);

    impl Fake {
        fn new(name: &str) -> (Self, UnixListener) {
            let dir = std::env::temp_dir().join(format!("acs-dc-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let listener = UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
            (Fake(dir), listener)
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn read_frame(stream: &mut UnixStream) -> Option<(u32, Value)> {
        let mut head = [0; 8];
        stream.read_exact(&mut head).ok()?;
        let length = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        let mut body = vec![0; length];
        stream.read_exact(&mut body).ok()?;
        let op = u32::from_le_bytes(head[..4].try_into().unwrap());
        Some((op, serde_json::from_slice(&body).unwrap()))
    }

    fn reply(stream: &mut UnixStream, op: u32, body: Value) {
        stream
            .write_all(&frame(op, body.to_string().as_bytes()))
            .unwrap();
    }

    fn accept(listener: &UnixListener) -> UnixStream {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let (op, hello) = read_frame(&mut stream).unwrap();
        assert_eq!((op, hello), (0, json!({ "v": 1, "client_id": "42" })));
        stream
    }

    fn start(dir: &Path, wanted: Option<Shown>) -> (Arc<Shared>, mpsc::Receiver<Status>) {
        let shared = Arc::new(Shared {
            wanted: Mutex::new(wanted),
            changed: Condvar::new(),
        });
        let (tx, rx) = mpsc::channel();
        let (worker, dir) = (shared.clone(), dir.to_path_buf());
        std::thread::spawn(move || {
            work(&worker, &dir, "42", 1000, |status| {
                let _ = tx.send(status);
            });
        });
        (shared, rx)
    }

    fn change(shared: &Shared, wanted: Option<Shown>) {
        *shared.wanted.lock().unwrap() = wanted;
        shared.changed.notify_all();
    }

    fn next(rx: &mpsc::Receiver<Status>) -> Status {
        rx.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    fn text(details: &str) -> Shown {
        Shown {
            details: details.to_string(),
            state: Some("Rust".to_string()),
        }
    }

    #[test]
    fn writes_what_is_shown() {
        let on = DiscordSettings {
            enabled: true,
            show_problem: true,
        };
        let id = |contest, task| ProblemId::new(contest, task).unwrap();
        let details = |settings, problem: Option<&ProblemId>| {
            shown(settings, problem, None).map(|shown| shown.details)
        };
        assert_eq!(
            details(on, Some(&id("abc452", "abc452_d"))).unwrap(),
            "ABC452 D を解いています"
        );
        assert_eq!(
            details(on, Some(&id("abc120", "arc100_b"))).unwrap(),
            "ABC120 B を解いています"
        );
        assert_eq!(details(on, None).unwrap(), "コードを書いています");
        // 問題を出さない設定では、どの問題かを書かない
        let hidden = DiscordSettings {
            show_problem: false,
            ..on
        };
        assert_eq!(
            details(hidden, Some(&id("abc452", "abc452_d"))).unwrap(),
            "問題を解いています"
        );
        assert_eq!(
            shown(on, None, Some(Language::Cpp)).unwrap().state,
            Some("C++".to_string())
        );
        // 初期値（オフ）では何も出さない
        assert_eq!(shown(DiscordSettings::default(), None, None), None);
    }

    #[test]
    fn takes_frames_that_arrive_in_pieces() {
        let whole = [frame(OP_FRAME, b"{}"), frame(OP_PING, b"[1]")].concat();
        let mut buffer = Vec::new();
        let mut got = Vec::new();
        for byte in whole {
            buffer.push(byte);
            while let Some(one) = take_frame(&mut buffer).unwrap() {
                got.push(one);
            }
        }
        assert_eq!(
            got,
            [(OP_FRAME, b"{}".to_vec()), (OP_PING, b"[1]".to_vec())]
        );
        let mut huge = [OP_FRAME.to_le_bytes(), u32::MAX.to_le_bytes()].concat();
        assert!(take_frame(&mut huge).is_err());
    }

    #[test]
    fn shows_changes_and_disconnects() {
        let (fake, listener) = Fake::new("show");
        let (shared, rx) = start(&fake.0, Some(text("a")));
        let mut stream = accept(&listener);
        reply(&mut stream, OP_FRAME, json!({ "evt": "READY" }));
        let (op, sent) = read_frame(&mut stream).unwrap();
        assert_eq!(op, OP_FRAME);
        assert_eq!(sent["cmd"], "SET_ACTIVITY");
        assert_eq!(sent["args"]["pid"], std::process::id());
        assert_eq!(
            sent["args"]["activity"],
            json!({ "details": "a", "state": "Rust", "timestamps": { "start": 1000 }, "instance": false })
        );
        // 返事の前の PING には答える
        reply(&mut stream, OP_PING, json!({ "x": 1 }));
        reply(
            &mut stream,
            OP_FRAME,
            json!({ "evt": null, "nonce": sent["nonce"] }),
        );
        assert_eq!(read_frame(&mut stream), Some((OP_PONG, json!({ "x": 1 }))));
        assert_eq!(next(&rx), Status::Waiting);
        assert_eq!(next(&rx), Status::Connected);
        // 続けて変えると、間を空けて最後のものだけを送る
        change(&shared, Some(text("b")));
        change(&shared, Some(text("c")));
        let (_, sent) = read_frame(&mut stream).unwrap();
        assert_eq!(sent["args"]["activity"]["details"], "c");
        reply(
            &mut stream,
            OP_FRAME,
            json!({ "evt": null, "nonce": sent["nonce"] }),
        );
        // オフにすると、すぐに切る
        let off = Instant::now();
        change(&shared, None);
        assert_eq!(read_frame(&mut stream), None);
        assert!(off.elapsed() < Duration::from_secs(3));
        assert_eq!(next(&rx), Status::Off);
        // もう一度オンにすると、つなぎ直す
        change(&shared, Some(text("d")));
        let mut stream = accept(&listener);
        reply(&mut stream, OP_FRAME, json!({ "evt": "READY" }));
        let (_, sent) = read_frame(&mut stream).unwrap();
        assert_eq!(sent["args"]["activity"]["details"], "d");
        change(&shared, None);
    }

    #[test]
    fn tells_why_discord_refused() {
        let (fake, listener) = Fake::new("refuse");
        let (shared, rx) = start(&fake.0, Some(text("a")));
        let mut stream = accept(&listener);
        reply(
            &mut stream,
            OP_CLOSE,
            json!({ "code": 4000, "message": "Invalid Client ID" }),
        );
        assert_eq!(next(&rx), Status::Waiting);
        assert_eq!(
            next(&rx),
            Status::Failed {
                message: "Discord に断られました：Invalid Client ID（4000）".to_string()
            }
        );
        change(&shared, None);
        assert_eq!(next(&rx), Status::Off);
    }

    // 本物の Discord に 20 秒だけ出す（自分のプロフィールに見えるので、ふだんは動かさない）：
    // cargo test --lib shows_on_real_discord -- --ignored --nocapture
    #[test]
    #[ignore]
    fn shows_on_real_discord() {
        let mut connection = match Connection::open(&std::env::temp_dir(), CLIENT_ID) {
            Ok(connection) => connection,
            Err(Problem::Gone) => panic!("Discord が起動していません"),
            Err(Problem::Refused(message)) => panic!("{message}"),
        };
        println!("READY");
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        connection.nonce += 1;
        let body = activity(&text("ABC452 D を解いています"), started, connection.nonce);
        connection
            .stream
            .write_all(&frame(OP_FRAME, body.to_string().as_bytes()))
            .unwrap();
        let answered = connection.wait_for(|reply| {
            if reply["nonce"] != "1" {
                return false;
            }
            println!("{}", reply["data"]);
            true
        });
        if let Err(Problem::Refused(message)) = answered {
            panic!("{message}");
        }
        std::thread::sleep(Duration::from_secs(20));
        assert!(connection.check().is_ok());
    }

    #[test]
    fn waits_while_discord_is_not_running() {
        let (fake, listener) = Fake::new("gone");
        drop(listener);
        let (shared, rx) = start(&fake.0, Some(text("a")));
        assert_eq!(next(&rx), Status::Waiting);
        change(&shared, None);
        assert_eq!(next(&rx), Status::Off);
    }
}
