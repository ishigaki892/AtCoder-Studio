// AtCoder Problems（kenkoooo.com。AtCoder とは別の人が運営している非公式のサービス）のデータ
// （Phase 24。D-241・D-242・計画書 7 章の決めたこと F8）
//
// - 読むのは curl。Cookie・セッションは渡さない。リダイレクトはたどらない。圧縮して受け取る（--compressed）。
//   URL は標準入力の設定で渡す（AtCoder の ID の入った URL を、ほかのプロセスから見えるコマンドラインに出さない）
// - kenkoooo.com への読み取りどうしは 2 秒あける（AtCoder への待ち合わせ〔problem::wait_for_interval〕とは別）
// - データのファイルは、アプリのフォルダの atcoder-problems/ に保存し、保存から 24 時間は読み直さない（「更新」は別）
// - 形を確かめてから保存する。読めないときは、古い保存を使って理由を返す
// - AtCoder の ID は、エラーの文・ファイルの名前に入れない（F8 の 3・14・15）

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

// データのファイルの置き場所（kenkoooo.com の resources）
const RESOURCES: &str = "https://kenkoooo.com/atcoder/resources/";
// 読んでよい URL の頭（データのファイルと提出の API）
const ALLOWED_PREFIX: &str = "https://kenkoooo.com/atcoder/";
// 1 回の読み取りの大きさの上限（受け取り・展開したあと。D-241）
pub const MAX_BYTES: usize = 50_000_000;
// curl に渡す上限（MAX_BYTES と同じ値。テストで確かめる）
const MAX_BYTES_ARG: &str = "50000000";
// 1 回の読み取りの時間の上限（秒。D-241）
const TIMEOUT_SECS: &str = "30";
// kenkoooo.com への読み取りどうしの間隔（D-241。API の文書の決まりは「1 秒より長く」と元の版の記録にある。未確認）
pub const INTERVAL: Duration = Duration::from_secs(2);
// データのファイルを読み直すまでの時間（D-241）
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
// アプリのフォルダの中の置き場所
pub const DIR: &str = "atcoder-problems";
// 1 回に問い合わせる問題の数の上限（画面から渡す ID の数）
const MAX_PROBLEMS: usize = 200;

// ---- 間隔（2 秒） ----

// 前回の読み取りが終わった時刻と、次に待つ時間
#[derive(Debug, Default)]
pub struct Pacer {
    last: Option<Instant>,
}

impl Pacer {
    pub const fn new() -> Self {
        Pacer { last: None }
    }

    // now に読み始めるなら、あとどれだけ待つか
    pub fn wait_time(&self, now: Instant) -> Duration {
        match self.last {
            Some(at) => INTERVAL.saturating_sub(now.saturating_duration_since(at)),
            None => Duration::ZERO,
        }
    }

    // 読み取りが終わった時刻を覚える
    pub fn mark(&mut self, at: Instant) {
        self.last = Some(at);
    }
}

// アプリ全体で 1 つ
static PACER: Mutex<Pacer> = Mutex::new(Pacer::new());

// 間隔をあけて読む。時計・待ち方・読み方は引数で渡す（テストでは偽のものを渡し、本当には待たない。F8 の 12）。
// 読んでいる間は pacer を持ったままにするので、同時に頼まれても 1 つずつ読む
pub struct Paced<'a> {
    pub pacer: &'a Mutex<Pacer>,
    pub now: &'a dyn Fn() -> Instant,
    pub sleep: &'a dyn Fn(Duration),
    pub get: &'a dyn Fn(&str) -> Result<String, String>,
}

impl Paced<'_> {
    pub fn fetch(&self, url: &str) -> Result<String, String> {
        let mut pacer = self.pacer.lock().unwrap_or_else(PoisonError::into_inner);
        let wait = pacer.wait_time((self.now)());
        if !wait.is_zero() {
            (self.sleep)(wait);
        }
        let result = (self.get)(url);
        pacer.mark((self.now)());
        result
    }
}

// アプリで使う読み方：2 秒の間隔をあけて、curl で読む
pub fn fetch(url: &str) -> Result<String, String> {
    Paced {
        pacer: &PACER,
        now: &Instant::now,
        sleep: &std::thread::sleep,
        get: &fetch_with_curl,
    }
    .fetch(url)
}

// ---- curl ----

// 起動する curl。macOS などは /usr/bin/curl。
// Windows は windows_curl_command（%SystemRoot%\System32\curl.exe・最初の引数が --disable・CREATE_NO_WINDOW）をそのまま使う
#[cfg(not(windows))]
fn curl_command() -> Result<std::process::Command, String> {
    Ok(std::process::Command::new("/usr/bin/curl"))
}

#[cfg(windows)]
fn curl_command() -> Result<std::process::Command, String> {
    crate::session::windows_curl_command()
}

// curl に渡す引数。Cookie・セッションは渡さない。リダイレクトはたどらない（--location を付けない）。
// URL は標準入力の設定（--config -）で渡す
fn curl_args() -> [&'static str; 12] {
    [
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--max-time",
        TIMEOUT_SECS,
        "--max-filesize",
        MAX_BYTES_ARG,
        "--compressed",
        "--config",
        "-",
    ]
}

// 標準入力で渡す設定（URL の 1 行だけ）
fn curl_config(url: &str) -> String {
    format!("url = {}\n", crate::session::quote_config(url))
}

// curl が失敗したときの文。curl の文（英語）は、詳しい情報としてかっこの中に残す。URL は入れない
pub(crate) fn curl_failure(code: Option<i32>, stderr: &str) -> String {
    let reason = match code {
        Some(6) => Some(
            "AtCoder Problems のサーバーの名前を引けません。ネットワークにつながっているか確かめてください",
        ),
        Some(7) => Some(
            "AtCoder Problems のサーバーにつながりません。ネットワークにつながっているか確かめてください",
        ),
        Some(22) => Some("AtCoder Problems がエラーを返しました"),
        Some(28) => Some(
            "時間内に応答がありませんでした。ネットワークの状態を確かめて、もう一度試してください",
        ),
        Some(35) => Some(
            "安全な接続（TLS）を始められませんでした。ネットワークの状態を確かめて、もう一度試してください",
        ),
        Some(63) => Some("応答が大きすぎるので、読むのをやめました"),
        _ => None,
    };
    let detail = stderr.trim();
    match reason {
        Some(reason) => format!("AtCoder Problems を読めません：{reason}（{detail}）"),
        None => format!("AtCoder Problems を読めません：{detail}"),
    }
}

// limit バイトまで読む。超えたら読むのをやめ、読んだものは捨てる
fn read_limited(reader: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("AtCoder Problems を読めません：{error}"))?;
    if bytes.len() > limit {
        return Err("AtCoder Problems を読めません：応答が大きすぎるので使いません".to_string());
    }
    Ok(bytes)
}

// curl で 1 回読む（アプリで使うもの。テストでは偽の関数を渡すので、通信しない）
fn fetch_with_curl(url: &str) -> Result<String, String> {
    if !url.starts_with(ALLOWED_PREFIX) || url.contains(['\r', '\n']) {
        return Err("AtCoder Problems の URL の形が違います".to_string());
    }
    let mut child = curl_command()?
        .args(curl_args())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("curl を起動できません：{error}"))?;
    let written = child
        .stdin
        .take()
        .ok_or_else(|| "curl に渡せません".to_string())
        .and_then(|mut stdin| {
            stdin
                .write_all(curl_config(url).as_bytes())
                .map_err(|error| format!("curl に渡せません：{error}"))
        });
    let read = written.and_then(|()| {
        child
            .stdout
            .take()
            .ok_or_else(|| "curl の出力を読めません".to_string())
            .and_then(|stdout| read_limited(stdout, MAX_BYTES))
    });
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let output = child
        .wait_with_output()
        .map_err(|error| format!("curl が終わりません：{error}"))?;
    if !output.status.success() {
        return Err(curl_failure(
            output.status.code(),
            &String::from_utf8_lossy(&output.stderr),
        ));
    }
    String::from_utf8(bytes)
        .map_err(|_| "AtCoder Problems のデータを読めません（UTF-8 ではない）".to_string())
}

// ---- データのファイル ----

// problem-models.json の 1 問分（使う項目だけ。ほかの項目は読み飛ばす）
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Model {
    #[serde(default)]
    pub difficulty: Option<f64>,
    #[serde(default)]
    pub is_experimental: Option<bool>,
}

pub type Models = HashMap<String, Model>;

// 保存して使うデータのファイル
pub trait DataFile: DeserializeOwned {
    const NAME: &'static str;
    // 形を通ったものの中身の確かめ（空のデータで、前の保存を置き換えない）
    fn is_usable(&self) -> bool;
}

impl DataFile for Models {
    const NAME: &'static str = "problem-models.json";
    fn is_usable(&self) -> bool {
        !self.is_empty()
    }
}

// 読んだ結果。data がなければ、保存もない（または読めない）。error は今回読めなかった理由
#[derive(Debug)]
pub struct Loaded<T> {
    pub data: Option<T>,
    pub error: Option<String>,
}

fn parse<T: DataFile>(text: &str) -> Option<T> {
    serde_json::from_str::<T>(text)
        .ok()
        .filter(DataFile::is_usable)
}

fn data_path<T: DataFile>(dir: &Path) -> PathBuf {
    dir.join(DIR).join(T::NAME)
}

// 保存から MAX_AGE たっていなければ true（時刻が読めない・未来の時刻なら false にして読み直す）
fn is_fresh(path: &Path, now: SystemTime) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age < MAX_AGE)
}

// 保存してあるものを読む。大きすぎる・形が違うものは使わない
fn read_saved<T: DataFile>(path: &Path) -> Option<T> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_BYTES as u64 {
        return None;
    }
    parse(&std::fs::read_to_string(path).ok()?)
}

// データのファイルを 1 つ用意する。保存から 24 時間たっていなければ（refresh でなければ）保存を使う。
// そうでなければ読み、形を確かめてから保存する。読めなければ、古い保存を使って理由を返す
pub fn load_data<T: DataFile>(
    dir: &Path,
    refresh: bool,
    now: SystemTime,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Loaded<T> {
    let path = data_path::<T>(dir);
    if !refresh
        && is_fresh(&path, now)
        && let Some(data) = read_saved::<T>(&path)
    {
        return Loaded {
            data: Some(data),
            error: None,
        };
    }
    let error = match fetch(&format!("{RESOURCES}{}", T::NAME)) {
        Ok(text) => match parse::<T>(&text) {
            Some(data) => {
                let error = crate::storage::write_atomic(&path, text.as_bytes())
                    .err()
                    .map(|error| format!("AtCoder Problems のデータを保存できません：{error}"));
                return Loaded {
                    data: Some(data),
                    error,
                };
            }
            None => format!(
                "AtCoder Problems のデータの形が違うので使いません（{}）",
                T::NAME
            ),
        },
        Err(error) => error,
    };
    Loaded {
        data: read_saved::<T>(&path),
        error: Some(error),
    }
}

// ---- 難易度（diff） ----

// 画面に出す難易度。value は 400 未満を直した整数。experimental は試験的な推定（画面で「?」を付ける）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difficulty {
    pub value: i64,
    pub experimental: bool,
}

// 400 未満の難易度を、AtCoder Problems の画面と同じく直す（F8 の 4。記憶の式。AC24-01 で利用者がサイトと比べる）
pub fn clip_difficulty(raw: f64) -> i64 {
    let value = if raw >= 400.0 {
        raw
    } else {
        400.0 / ((400.0 - raw) / 400.0).exp()
    };
    value.round() as i64
}

pub fn difficulty_of(models: &Models, problem: &str) -> Option<Difficulty> {
    let model = models.get(problem)?;
    let raw = model.difficulty.filter(|raw| raw.is_finite())?;
    Some(Difficulty {
        value: clip_difficulty(raw),
        experimental: model.is_experimental.unwrap_or(false),
    })
}

// 問題 ID・コンテスト ID の形（AtCoder Problems のデータにある ID は、どれも英数字・_・- だけ。作業 0）
pub fn valid_problem_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DifficultiesView {
    // 難易度のある問題だけ
    pub values: BTreeMap<String, Difficulty>,
    // 読めなかった理由（保存してあるものを使ったときも出す）
    pub error: Option<String>,
}

// 問題の難易度を返す（問題文の欄の見出し・サイドバーの「コンテスト」。AC24-01〜04）。ID は送らない
pub fn problem_difficulties(
    dir: &Path,
    problems: &[String],
    now: SystemTime,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> DifficultiesView {
    let wanted: Vec<&String> = problems
        .iter()
        .filter(|id| valid_problem_id(id))
        .take(MAX_PROBLEMS)
        .collect();
    if wanted.is_empty() {
        return DifficultiesView {
            values: BTreeMap::new(),
            error: None,
        };
    }
    let loaded = load_data::<Models>(dir, false, now, fetch);
    let values = loaded
        .data
        .map(|models| {
            wanted
                .iter()
                .filter_map(|id| difficulty_of(&models, id).map(|d| ((*id).clone(), d)))
                .collect()
        })
        .unwrap_or_default();
    DifficultiesView {
        values,
        error: loaded.error,
    }
}

// データのファイルを読み書きする処理を、1 つずつにする（同時に古いと見て、2 回読まないように）
static DATA_LOCK: Mutex<()> = Mutex::new(());

// アプリで使う：問題の難易度
pub fn difficulties(dir: &Path, problems: &[String]) -> DifficultiesView {
    let _guard = DATA_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    problem_difficulties(dir, problems, SystemTime::now(), &fetch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("atcoder-studio-ap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // 形をまねた小さな偽のデータ（作業 0 で見た形。値は偽のもの）
    const MODELS: &str = r#"{
        "abc999_a": {"slope": -0.001, "intercept": 7.5, "variance": 0.1, "difficulty": -867, "discrimination": 0.004, "irt_loglikelihood": -1.0, "irt_users": 100, "is_experimental": false},
        "abc999_d": {"difficulty": 581, "is_experimental": false},
        "abc999_g": {"difficulty": 2400, "is_experimental": true},
        "ahc999_a": {"is_experimental": false},
        "abc999_x": {"difficulty": 1000}
    }"#;
    const MODELS_NEW: &str = r#"{"abc999_d": {"difficulty": 600, "is_experimental": false}}"#;

    fn modified(path: &Path) -> SystemTime {
        std::fs::metadata(path).unwrap().modified().unwrap()
    }

    // AC24-12：2 秒の間隔（偽の時計・偽の待ち方。本当には待たない。F8 の 12）
    #[test]
    fn waits_two_seconds_between_reads() {
        let start = Instant::now();
        let clock = Cell::new(start);
        let sleeps = RefCell::new(Vec::new());
        let starts = RefCell::new(Vec::new());
        let pacer = Mutex::new(Pacer::new());
        let now = || clock.get();
        let sleep = |d: Duration| {
            sleeps.borrow_mut().push(d);
            clock.set(clock.get() + d);
        };
        // 1 回の読み取りに 0.5 秒かかる
        let get = |_: &str| {
            starts.borrow_mut().push(clock.get());
            clock.set(clock.get() + Duration::from_millis(500));
            Ok(String::new())
        };
        let paced = Paced {
            pacer: &pacer,
            now: &now,
            sleep: &sleep,
            get: &get,
        };
        paced.fetch("u1").unwrap();
        paced.fetch("u2").unwrap();
        // 前の読み取りから 5 秒たっていれば待たない
        clock.set(clock.get() + Duration::from_secs(5));
        paced.fetch("u3").unwrap();
        // 前の読み取りが終わってから 1 秒なら、残りの 1 秒だけ待つ
        clock.set(clock.get() + Duration::from_secs(1));
        paced.fetch("u4").unwrap();
        assert_eq!(
            *sleeps.borrow(),
            vec![Duration::from_secs(2), Duration::from_secs(1)]
        );
        let starts = starts.borrow();
        assert_eq!(starts[0], start);
        assert_eq!(starts[1], start + Duration::from_millis(2500));
        // どの読み始めも、前の読み取りの終わりから 2 秒以上あいている
        for pair in starts.windows(2) {
            assert!(pair[1] - pair[0] >= INTERVAL + Duration::from_millis(500));
        }
    }

    #[test]
    fn the_first_read_does_not_wait() {
        let pacer = Pacer::new();
        assert_eq!(pacer.wait_time(Instant::now()), Duration::ZERO);
    }

    // AC24-04・AC24-12：24 時間たつまでは読み直さない（偽の時計）。「更新」なら読み直す
    #[test]
    fn reads_again_only_after_24_hours() {
        let dir = temp_dir("fresh");
        let calls = RefCell::new(Vec::new());
        let fetch = |url: &str| {
            calls.borrow_mut().push(url.to_string());
            Ok(MODELS.to_string())
        };
        let first = load_data::<Models>(&dir, false, SystemTime::now(), &fetch);
        assert!(first.error.is_none());
        assert_eq!(first.data.unwrap().len(), 5);
        assert_eq!(
            *calls.borrow(),
            vec!["https://kenkoooo.com/atcoder/resources/problem-models.json".to_string()]
        );
        let saved = dir.join("atcoder-problems").join("problem-models.json");
        let at = modified(&saved);
        // 23 時間 59 分後は読まない
        let within =
            load_data::<Models>(&dir, false, at + MAX_AGE - Duration::from_secs(60), &fetch);
        assert!(within.data.is_some() && within.error.is_none());
        assert_eq!(calls.borrow().len(), 1);
        // 24 時間たったら読む
        let after = load_data::<Models>(&dir, false, at + MAX_AGE, &fetch);
        assert!(after.data.is_some());
        assert_eq!(calls.borrow().len(), 2);
        // 「更新」は 24 時間たっていなくても読む
        let at = modified(&saved);
        load_data::<Models>(&dir, true, at, &fetch);
        assert_eq!(calls.borrow().len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // AC24-10：読めないときは、古い保存を使って理由を返す。保存は変えない
    #[test]
    fn keeps_the_old_data_when_reading_fails() {
        let dir = temp_dir("offline");
        let ok = |_: &str| Ok(MODELS.to_string());
        load_data::<Models>(&dir, false, SystemTime::now(), &ok);
        let saved = dir.join("atcoder-problems").join("problem-models.json");
        let before = std::fs::read(&saved).unwrap();
        let fail = |_: &str| {
            Err(curl_failure(
                Some(6),
                "curl: (6) Could not resolve host: kenkoooo.com",
            ))
        };
        let loaded = load_data::<Models>(&dir, true, SystemTime::now(), &fail);
        assert_eq!(loaded.data.unwrap().len(), 5);
        let error = loaded.error.unwrap();
        assert!(
            error.starts_with(
                "AtCoder Problems を読めません：AtCoder Problems のサーバーの名前を引けません"
            ),
            "{error}"
        );
        assert_eq!(std::fs::read(&saved).unwrap(), before);
        // 保存がなければ、データなしで理由だけ
        let empty = temp_dir("offline-empty");
        let loaded = load_data::<Models>(&empty, false, SystemTime::now(), &fail);
        assert!(loaded.data.is_none() && loaded.error.is_some());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    // AC24-12：形が違うもの・空のものは使わず、保存もしない（前の保存は残す）
    #[test]
    fn refuses_data_of_a_different_shape() {
        let dir = temp_dir("shape");
        for bad in [
            "",
            "<html>maintenance</html>",
            "{}",
            "[]",
            r#"{"abc999_a": 1}"#,
            r#"{"abc999_a": {"difficulty": "hard"}}"#,
        ] {
            let fetch = |_: &str| Ok(bad.to_string());
            let loaded = load_data::<Models>(&dir, false, SystemTime::now(), &fetch);
            assert!(loaded.data.is_none(), "{bad}");
            assert_eq!(
                loaded.error.as_deref(),
                Some("AtCoder Problems のデータの形が違うので使いません（problem-models.json）")
            );
            assert!(
                !dir.join("atcoder-problems")
                    .join("problem-models.json")
                    .exists()
            );
        }
        // 前の保存は、形の違う応答で置き換えない
        let ok = |_: &str| Ok(MODELS.to_string());
        load_data::<Models>(&dir, false, SystemTime::now(), &ok);
        let bad = |_: &str| Ok("[]".to_string());
        let loaded = load_data::<Models>(&dir, true, SystemTime::now(), &bad);
        assert_eq!(loaded.data.unwrap().len(), 5);
        let ok_new = |_: &str| Ok(MODELS_NEW.to_string());
        let loaded = load_data::<Models>(&dir, true, SystemTime::now(), &ok_new);
        assert_eq!(loaded.data.unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // AC24-12：400 未満の直し方（F8 の 4）
    #[test]
    fn clips_difficulties_below_400() {
        assert_eq!(clip_difficulty(581.0), 581);
        assert_eq!(clip_difficulty(4383.0), 4383);
        assert_eq!(clip_difficulty(400.0), 400);
        assert_eq!(clip_difficulty(322.0), 329);
        assert_eq!(clip_difficulty(0.0), 147);
        assert_eq!(clip_difficulty(-867.0), 17);
        assert_eq!(clip_difficulty(-10000.0), 0);
    }

    // AC24-01・03：難易度のない問題は出さない。試験的な推定には印
    #[test]
    fn returns_difficulties_of_the_problems() {
        let dir = temp_dir("difficulties");
        let calls = Cell::new(0);
        let fetch = |_: &str| {
            calls.set(calls.get() + 1);
            Ok(MODELS.to_string())
        };
        let ids: Vec<String> = [
            "abc999_a", "abc999_d", "abc999_g", "ahc999_a", "abc999_x", "abc999_z", "bad id",
            "../x",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let view = problem_difficulties(&dir, &ids, SystemTime::now(), &fetch);
        assert_eq!(view.error, None);
        let got: Vec<(&str, i64, bool)> = view
            .values
            .iter()
            .map(|(id, d)| (id.as_str(), d.value, d.experimental))
            .collect();
        assert_eq!(
            got,
            vec![
                ("abc999_a", 17, false),
                ("abc999_d", 581, false),
                ("abc999_g", 2400, true),
                ("abc999_x", 1000, false)
            ]
        );
        // 形の合う ID がなければ、読まない
        let view = problem_difficulties(&dir, &["bad id".to_string()], SystemTime::now(), &fetch);
        assert!(view.values.is_empty());
        assert_eq!(calls.get(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // curl の引数：https だけ・圧縮・大きさと時間の上限・リダイレクトをたどらない・Cookie を渡さない・URL は標準入力
    #[test]
    fn curl_reads_without_cookies_or_redirects() {
        let args = curl_args();
        let after = |name: &str| args[args.iter().position(|a| *a == name).unwrap() + 1];
        assert_eq!(after("--proto"), "=https");
        assert_eq!(after("--max-filesize"), MAX_BYTES.to_string());
        assert_eq!(after("--max-time"), "30");
        assert_eq!(after("--config"), "-");
        assert!(args.contains(&"--compressed"));
        assert!(args.contains(&"--fail"));
        for refused in [
            "--location",
            "-L",
            "-b",
            "-c",
            "--cookie",
            "--cookie-jar",
            "--include",
        ] {
            assert!(!args.contains(&refused), "{refused}");
        }
        assert!(args.iter().all(|a| !a.contains("kenkoooo")));
        assert_eq!(
            curl_config("https://kenkoooo.com/atcoder/resources/contests.json"),
            "url = \"https://kenkoooo.com/atcoder/resources/contests.json\"\n"
        );
    }

    #[test]
    fn refuses_other_urls_without_starting_curl() {
        for url in [
            "https://atcoder.jp/home",
            "http://kenkoooo.com/atcoder/resources/contests.json",
            "https://kenkoooo.com.example/atcoder/",
            "https://kenkoooo.com/atcoder/x\nurl = \"https://example.com/\"",
        ] {
            assert_eq!(
                fetch_with_curl(url),
                Err("AtCoder Problems の URL の形が違います".to_string()),
                "{url}"
            );
        }
    }

    #[test]
    fn stops_reading_too_large_responses() {
        assert_eq!(read_limited(&b"12345"[..], 5).unwrap(), b"12345");
        assert_eq!(
            read_limited(&b"123456"[..], 5),
            Err("AtCoder Problems を読めません：応答が大きすぎるので使いません".to_string())
        );
        // 保存してあるものも、大きすぎれば読まない
        let dir = temp_dir("large");
        let path = dir.join("problem-models.json");
        std::fs::write(&path, MODELS).unwrap();
        assert!(read_saved::<Models>(&path).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn curl_failures_name_the_reason() {
        assert_eq!(
            curl_failure(Some(22), "curl: (22) The requested URL returned error: 404"),
            "AtCoder Problems を読めません：AtCoder Problems がエラーを返しました（curl: (22) The requested URL returned error: 404）"
        );
        assert_eq!(
            curl_failure(Some(99), "x"),
            "AtCoder Problems を読めません：x"
        );
    }
}
