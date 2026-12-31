// kp の実行の可視化（Phase 53）：行ごとの実行回数（作業 1。D-290）と、watch の変数の移り変わり（作業 2。D-291）
//
// 移り変わりは、`kpc build --trace` の C++ を同じように動かし、KPC_TRACE_OUT のファイルに 1 行 1 つの JSON で受け取る
// （visual.md 3 章）。1 行ごとに書き出されるので、途中で落ちても・止めても、そこまでの記録を使える。
// 以下は、実行回数について：
// `kpc build --profile` が作る、回数を数える C++ を、通常実行と同じ引数でビルドして 1 回動かす。
// 回数は、環境変数 KPC_PROFILE_OUT で渡したファイルに JSON で書かれる（kpc の docs/design/visual.md 2 章）。
// 上限（KPC_PROFILE_LIMIT_MS）を過ぎると、プログラムが自分で、そこまでの回数を書いて終わる。TLE になるコードも見られる。
// 通常実行・提出の C++ とは置き場所を分ける。結果は保存しない（実行履歴にも入れない）
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use crate::cpp;
use crate::kp;
use crate::language::{LangSettings, Language};
use crate::process::{self, Limits, OUTPUT_LIMIT, Outcome, RUN_TIME_LIMIT};
use crate::random::{Helper, command, pipe_input, run_helper_with};
use crate::run::{
    Finish, LogKind, NOT_CHECKED, Program, RunEvent, announce_cpp, build_cpp, converted_kp, info,
    millis, outcome_of, relative, select_cases, send, shown, test_cases,
};
use crate::toolchain::{self, Target};

// 何を記録するか。C++ の変換の指定・結果を受け取る環境変数・置き場所（target/kp/<name>/）が変わる
struct Mode {
    option: &'static str,
    variable: &'static str,
    name: &'static str,
    title: &'static str,
}

const PROFILE: Mode = Mode {
    option: "--profile",
    variable: "KPC_PROFILE_OUT",
    name: "profile",
    title: "実行回数",
};

const TRACE: Mode = Mode {
    option: "--trace",
    variable: "KPC_TRACE_OUT",
    name: "trace",
    title: "変数の移り変わり",
};

impl Mode {
    // 置き場所（パッケージからの相対）
    fn generated(&self) -> String {
        format!("target/kp/{}/main.cpp", self.name)
    }

    fn executable(&self) -> String {
        format!("target/kp/{}/main", self.name)
    }

    fn result(&self) -> String {
        format!("target/kp/{}/result.json", self.name)
    }
}

// 上限を過ぎてから、プログラムが結果を書いて終わるのを待つ時間。上限は動き出してから測られるので、
// 起動の遅れ（ビルドの直後の OS の検査など）の分も見込む（kpc profile と同じ 30 秒）
const GRACE: Duration = Duration::from_secs(30);

// 生成器の出力（入力）の大きさの上限（計算量と同じ）
const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;

// どの入力で測るか
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ProfileInput {
    // 通常実行と同じ input.txt（なければ空）
    File,
    // テストケース（`sample-N`・`kp-sample-N`・`random-N`）
    Case { name: String },
    // examples/ の生成器に seed を渡して作る
    Generator,
}

// 1 行の回数。line は main.kp の行（1 始まり）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineCount {
    pub line: u32,
    pub count: u64,
}

// 要素をなめる操作（`a.insert(i, x)`・`x in a` など）の、行と操作ごとの合計（kpc 0.1.13 から。D-305）
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Scan {
    line: u32,
    op: String,
    // 呼んだ回数と、触った要素の数の合計
    calls: u64,
    items: u64,
}

// 時間のかかった、遅い書き方の行（画面に出す）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlowLine {
    pub line: u32,
    // 書き方・何に時間がかかるか・直し方
    pub what: String,
    pub why: String,
    pub fix: String,
    pub calls: u64,
    pub items: u64,
}

impl Scan {
    // 本当に時間がかかっているか。境目は kpc の profile::Scan::slow と同じ（約 0.2 秒にあたる）。
    // 1 回だけの操作は、書き方を変えても速くならないので除く
    fn slow(&self) -> bool {
        let limit = match self.op.as_str() {
            "sort" | "sorted" => 10_000_000,
            _ => 500_000_000,
        };
        self.calls > 1 && self.items >= limit
    }

    // （書き方, 何に時間がかかるか, 直し方）。文は kpc の profile::Scan::advice に合わせる
    fn advice(&self) -> (&str, &str, &str) {
        let op = self.op.as_str();
        match op {
            "in" => (
                "x in a",
                "見つかるまで前から順に調べる",
                "`set` か `hashset` に入れて調べる。値が小さい整数なら `[bool]` の印でもよい",
            ),
            "index" => (
                op,
                "見つかるまで前から順に調べる",
                "値から位置を引く `map`（値が小さい整数なら配列）を先に作っておく",
            ),
            "count" => (
                op,
                "全部の要素を調べる",
                "値ごとの個数を `map` か配列に数えておく",
            ),
            "insert" | "remove_at" => (
                op,
                "後ろの要素を 1 つずつずらす",
                "先頭と末尾だけなら `deque`、小さい順に保つためなら `ordset`・`ordmultiset` を使う",
            ),
            "sum" => (
                op,
                "全部の要素を足す",
                "`p = prefix(a)` を 1 回作って `p[r] - p[l]` で引く。途中で値が変わるなら `fenwick`、全体の合計だけなら変数で持つ",
            ),
            "max" | "min" | "argmax" | "argmin" => (
                op,
                "全部の要素を調べる",
                "これまでの最大・最小を変数で持つ。取り出しながらなら `maxheap`・`minheap`、区間なら `segtree` を使う",
            ),
            "sort" | "sorted" => (
                op,
                "毎回並べ替える",
                "ループの外で 1 回だけ並べ替える。要素を足しながらなら `multiset`・`minheap` を使う",
            ),
            "rev" | "reversed" => (
                op,
                "全部の要素を写す",
                "逆から読むだけなら `for i in (0..n).rev()` や `a[^(i + 1)]` を使う",
            ),
            "slice" => (
                "a[l..r]",
                "切り出すたびに新しい配列・文字列に写す",
                "写さずに `for i in l..r` で元の `a[i]` を読む。文字列を比べるだけなら `rolling_hash` を使う",
            ),
            "+" => (
                "a + b",
                "足すたびに全部を写した新しい配列を作る",
                "末尾に足すなら `a += b` か `a.push(x)` を使う",
            ),
            "s = s +" => (
                "s = s + x",
                "足すたびに文字列の全部を写す",
                "`s += x` と書く",
            ),
            // この先の kpc が足した操作
            _ => (op, "多くの要素を触る", "ループの外に出せないか考える"),
        }
    }
}

// 遅い書き方の行（重い順）
fn slow_lines(scans: &[Scan]) -> Vec<SlowLine> {
    let mut slow: Vec<&Scan> = scans.iter().filter(|scan| scan.slow()).collect();
    slow.sort_by(|a, b| b.items.cmp(&a.items).then(a.line.cmp(&b.line)));
    slow.into_iter()
        .map(|scan| {
            let (what, why, fix) = scan.advice();
            SlowLine {
                line: scan.line,
                what: what.to_string(),
                why: why.to_string(),
                fix: fix.to_string(),
                calls: scan.calls,
                items: scan.items,
            }
        })
        .collect()
}

// 測った結果（Finish::Profiled に入れる）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profiled {
    // 文のある行だけ。一度も通らなかった行は 0
    pub lines: Vec<LineCount>,
    // 時間のかかった、遅い書き方の行（重い順。kpc 0.1.13 より前なら空）
    pub slow: Vec<SlowLine>,
    // 最後まで動いたか（偽なら、上限で打ち切ったところまでの回数）
    pub finished: bool,
    // 入力の説明（「test/input.txt」「sample-1」「生成器（seed 1）」など）
    pub input: String,
    // 終了コード（打ち切ったときは kpc の決めた 124）
    pub exit_code: i32,
}

// 変数の移り変わりの記録（Finish::Traced に入れる）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Traced {
    // kpc の書いた記録（1 行 1 つの JSON。kpc が 16 MiB までに抑える）。画面で読む
    pub text: String,
    pub input: String,
    // 最後まで動かなかったときの理由。記録は、そこまでのもの
    pub problem: Option<String>,
}

// プログラムが書いた結果のファイル
#[derive(Deserialize)]
struct Output {
    version: u32,
    finished: bool,
    lines: Vec<LineCount>,
    // kpc 0.1.13 から
    #[serde(default)]
    scans: Vec<Scan>,
}

fn parse(text: &str) -> Result<Output, String> {
    let output: Output = serde_json::from_str(text)
        .map_err(|error| format!("実行回数の結果を読めません：{error}"))?;
    if output.version != 1 {
        return Err(format!(
            "実行回数の結果の形（version {}）に対応していません。AtCoder Studio を新しくしてください",
            output.version
        ));
    }
    Ok(output)
}

fn failed(message: impl Into<String>) -> Finish {
    Finish::Failed {
        message: message.into(),
    }
}

fn stopped(channel: &Channel<RunEvent>) -> Finish {
    info(channel, format!("\n止めました。{NOT_CHECKED}\n"));
    Finish::Ran {
        outcome: outcome_of(Outcome::Stopped),
        elapsed_ms: 0,
        output_left_open: false,
    }
}

// 測る前に決まる入力
enum Source {
    File(File),
    Empty,
    Generator(String),
}

// 入力を決める（ビルドの前に確かめる）。説明も返す
fn pick_input(dir: &Path, input: &ProfileInput) -> Result<(Source, String), String> {
    let bins = [kp::BIN.to_string()];
    let tests = toolchain::test_dir(dir, &bins, kp::BIN);
    let open = |path: &Path| {
        File::open(path)
            .map(Source::File)
            .map_err(|error| format!("入力ファイルを開けません：{error}"))
    };
    match input {
        ProfileInput::File => {
            let path = tests.dir.map(|test| test.join("input.txt"));
            match path.filter(|path| path.is_file()) {
                Some(path) => Ok((open(&path)?, relative(dir, &path))),
                None => Ok((Source::Empty, "空の入力（input.txt なし）".to_string())),
            }
        }
        ProfileInput::Case { name } => {
            let cases = tests.dir.as_deref().map(test_cases).unwrap_or_default();
            // 名前は、フォルダにあるケースと照らすだけで、パスとしては使わない
            let picked = select_cases(cases, Some(std::slice::from_ref(name)))?;
            let (_, path) = picked
                .first()
                .ok_or_else(|| format!("指定したケースがありません：{name}"))?;
            Ok((open(path)?, name.clone()))
        }
        ProfileInput::Generator => {
            let name =
                crate::complexity::generator_name(&bins, &kp::example_names(dir), kp::BIN)
                    .ok_or("生成器がありません。examples/gen.kp（または examples/main_gen.kp）を作ってください")?;
            Ok((Source::Generator(name), String::new()))
        }
    }
}

// 動かすもの。dir はパッケージのディレクトリ（canonicalize 済み）、seed は生成器に渡す値
pub(crate) struct Request<'a> {
    pub dir: &'a Path,
    pub target: &'a Target,
    pub input: &'a ProfileInput,
    pub langs: &'a LangSettings,
    pub seed: u64,
    // 動き出してから打ち切るまでの時間
    pub limit: Duration,
}

// 動かした結果。output は、プログラムが書いた結果のファイルの中身
struct Recorded {
    outcome: Outcome,
    label: String,
    output: Option<String>,
    stdout: Vec<u8>,
}

// 行ごとの実行回数を測る
pub(crate) fn profile_target(
    request: &Request,
    cancel: &Arc<AtomicBool>,
    channel: &Channel<RunEvent>,
) -> Finish {
    match measure(request, cancel, channel) {
        Ok(profiled) => Finish::Profiled(Box::new(profiled)),
        Err(finish) => finish,
    }
}

fn measure(
    request: &Request,
    cancel: &Arc<AtomicBool>,
    channel: &Channel<RunEvent>,
) -> Result<Profiled, Finish> {
    let recorded = record(&PROFILE, request, cancel, channel)?;
    if let (Outcome::Exited(code), Some(text)) = (recorded.outcome, &recorded.output) {
        let output = parse(text).map_err(failed)?;
        return Ok(Profiled {
            slow: slow_lines(&output.scans),
            lines: output.lines,
            finished: output.finished,
            input: recorded.label,
            exit_code: code,
        });
    }
    let why = describe(recorded.outcome);
    Err(failed(format!(
        "プログラムが途中で終わったので、実行回数を受け取れませんでした（{why}）。「デバッグ」などで原因を確かめてください"
    )))
}

// watch の変数の移り変わりを記録する
pub(crate) fn trace_target(
    request: &Request,
    cancel: &Arc<AtomicBool>,
    channel: &Channel<RunEvent>,
) -> Finish {
    let recorded = match record(&TRACE, request, cancel, channel) {
        Ok(recorded) => recorded,
        Err(finish) => return finish,
    };
    // 小さい入力で見るものなので、出力もログに出す（答えと見比べられるように）
    let stdout = shown(&recorded.stdout);
    if !stdout.is_empty() {
        send(
            channel,
            RunEvent::Log {
                kind: LogKind::Stdout,
                text: stdout,
            },
        );
    }
    let why = describe(recorded.outcome);
    let Some(text) = recorded.output else {
        return failed(format!("変数の移り変わりを受け取れませんでした（{why}）"));
    };
    // 1 行目は {"version":1}
    let version = text
        .lines()
        .next()
        .and_then(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .and_then(|head| head["version"].as_u64());
    if version != Some(1) {
        return failed(
            "変数の移り変わりの記録の形に対応していません。AtCoder Studio を新しくしてください",
        );
    }
    Finish::Traced(Box::new(Traced {
        text,
        input: recorded.label,
        problem: (recorded.outcome != Outcome::Exited(0)).then_some(why),
    }))
}

// 終わり方の短い説明
fn describe(outcome: Outcome) -> String {
    match outcome {
        Outcome::Exited(code) => format!("終了コード {code}"),
        Outcome::Signaled(signal) => format!("シグナル {signal}"),
        Outcome::TimedOut => "時間切れ".to_string(),
        Outcome::OutputLimit(_) => {
            format!("出力が {} MiB を超えた", OUTPUT_LIMIT / 1024 / 1024)
        }
        Outcome::Stopped => "停止".to_string(),
    }
}

// 変換・ビルドして、1 回動かす。止めたときは Err（終わり方）
fn record(
    mode: &Mode,
    request: &Request,
    cancel: &Arc<AtomicBool>,
    channel: &Channel<RunEvent>,
) -> Result<Recorded, Finish> {
    let &Request {
        dir,
        target,
        input,
        langs,
        seed,
        limit,
    } = request;
    let title = mode.title;
    if target.language != Language::Kp {
        return Err(failed(format!("{title}を見られるのは kp だけです")));
    }
    info(channel, format!("{title}：{}（kp）\n", kp::SOURCE));
    let (source, mut label) = pick_input(dir, input).map_err(failed)?;
    let kpc = kp::find_kpc(&langs.kp).map_err(failed)?;
    info(channel, format!("変換器：kpc（{}）\n", kpc.display()));
    let compiler = announce_cpp(&langs.cpp, channel)?;
    let generated = mode.generated();

    info(
        channel,
        format!("\n変換しています…（main.kp → {generated}）\n"),
    );
    converted_kp(
        kp::convert_recording(&kpc, dir, mode.option, &generated, cancel),
        channel,
    )?;
    if let Source::Generator(name) = &source {
        converted_kp(kp::convert_example(&kpc, dir, name, cancel), channel)?;
    }

    info(channel, "\nビルドしています…\n");
    let mut diagnostics = Vec::new();
    let executable = dir.join(mode.executable());
    let mut build = |source: &str, output: &Path| {
        build_cpp(
            &compiler,
            dir,
            cpp::build_args_for(true, source, output, &langs.cpp),
            output,
            &mut diagnostics,
            cancel,
            channel,
        )
    };
    build(&generated, &executable)?;
    let stdin = match source {
        Source::File(file) => Some(file),
        Source::Empty => None,
        Source::Generator(name) => {
            let output = cpp::example_output_path(dir, &name);
            build(&kp::example_generated(&name), &output)?;
            label = format!("生成器（examples/{name}.kp、seed {seed}）");
            let made = run_helper_with(
                "生成器",
                &Program::native(output),
                dir,
                seed,
                None,
                None,
                MAX_INPUT_BYTES,
                cancel,
                &mut |event| send(channel, event),
            );
            match made {
                Helper::Done(bytes) => Some(pipe_input(&bytes).map_err(failed)?),
                Helper::Stopped => return Err(stopped(channel)),
                Helper::Failed(message) => return Err(failed(message)),
            }
        }
    };

    info(
        channel,
        format!(
            "標準入力：{label}\n\n記録しながら実行しています…（{} 秒で打ち切ります）\n",
            limit.as_secs_f64()
        ),
    );
    let result_path = dir.join(mode.result());
    // 前の結果を、今回のものと取り違えないように消す
    let _ = std::fs::remove_file(&result_path);
    let mut program = command(&Program::native(executable), dir);
    program.env(mode.variable, &result_path);
    // 実行回数は、上限を過ぎるとプログラムが自分で書いて終わるので、そのぶん待つ
    let mut wait = limit;
    if mode.name == PROFILE.name {
        program.env("KPC_PROFILE_LIMIT_MS", limit.as_millis().to_string());
        wait += GRACE;
    }
    let run = process::run(
        program,
        stdin,
        &Limits {
            time: Some(wait),
            output: OUTPUT_LIMIT,
            memory: None,
        },
        cancel,
        |_, _| {},
    )
    .map_err(failed)?;
    let stderr = shown(&run.stderr);
    if !stderr.is_empty() {
        send(
            channel,
            RunEvent::Log {
                kind: LogKind::Stderr,
                text: stderr,
            },
        );
    }
    if run.outcome == Outcome::Stopped {
        return Err(stopped(channel));
    }
    info(
        channel,
        format!(
            "{} ms（記録する分、ふだんより遅くなります）\n",
            millis(run.elapsed)
        ),
    );
    // 止めたときに文字の途中で切れていても読めるように、UTF-8 でない部分は置き換える
    let output = std::fs::read(&result_path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    Ok(Recorded {
        outcome: run.outcome,
        label,
        output,
        stdout: run.stdout,
    })
}

// 測り始めてから打ち切るまでの時間（通常実行の上限と同じ）
pub const LIMIT: Duration = RUN_TIME_LIMIT;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_result_of_kpc() {
        let output =
            parse(r#"{"version":1,"finished":false,"lines":[{"line":2,"count":0},{"line":7,"count":16}]}"#)
                .unwrap();
        assert!(!output.finished);
        assert_eq!(output.lines[1], LineCount { line: 7, count: 16 });
        assert!(parse(r#"{"version":2,"finished":true,"lines":[]}"#).is_err());
        assert!(parse("").is_err());
    }

    // 遅い書き方は、時間のかかったものだけを、重い順に出す（D-305）
    #[test]
    fn picks_only_costly_scans() {
        // kpc 0.1.13 より前の結果には scans がない
        let old = parse(r#"{"version":1,"finished":true,"lines":[]}"#).unwrap();
        assert!(slow_lines(&old.scans).is_empty());
        let output = parse(
            r#"{"version":1,"finished":true,"lines":[],"scans":[
                {"line":5,"op":"sorted","calls":1000,"items":10000000},
                {"line":4,"op":"in","calls":60000,"items":499999999},
                {"line":3,"op":"insert","calls":60000,"items":1800000000},
                {"line":6,"op":"sort","calls":1,"items":20000000},
                {"line":7,"op":"new-op","calls":2,"items":500000000}]}"#,
        )
        .unwrap();
        let slow = slow_lines(&output.scans);
        let got: Vec<(u32, &str)> = slow.iter().map(|s| (s.line, s.what.as_str())).collect();
        assert_eq!(got, [(3, "insert"), (7, "new-op"), (5, "sorted")]);
        assert!(slow[0].fix.contains("`deque`"));
    }

    #[test]
    fn reads_the_input_from_the_screen() {
        let read = |text: &str| serde_json::from_str::<ProfileInput>(text).unwrap();
        assert_eq!(read(r#"{"kind":"file"}"#), ProfileInput::File);
        assert_eq!(read(r#"{"kind":"generator"}"#), ProfileInput::Generator);
        assert_eq!(
            read(r#"{"kind":"case","name":"sample-1"}"#),
            ProfileInput::Case {
                name: "sample-1".to_string()
            }
        );
    }

    #[test]
    fn picks_only_existing_inputs() {
        let dir = std::env::temp_dir().join(format!("acds-profile-in-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("test")).unwrap();
        let case = |name: &str| ProfileInput::Case {
            name: name.to_string(),
        };
        let (source, _) = pick_input(&dir, &ProfileInput::File).unwrap();
        assert!(matches!(source, Source::Empty));
        std::fs::write(dir.join("test/input.txt"), "1\n").unwrap();
        std::fs::write(dir.join("test/sample-1.in"), "1\n").unwrap();
        let (source, label) = pick_input(&dir, &ProfileInput::File).unwrap();
        assert!(matches!(source, Source::File(_)));
        assert_eq!(label, "test/input.txt");
        assert_eq!(pick_input(&dir, &case("sample-1")).unwrap().1, "sample-1");
        assert!(pick_input(&dir, &case("sample-2")).is_err());
        assert!(pick_input(&dir, &case("../test/sample-1")).is_err());
        assert!(pick_input(&dir, &ProfileInput::Generator).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 本物の kpc と g++ で測る。kpc の場所を環境変数 KPC_TEST_KPC で渡したときだけ動かす（0.1.6 以上）
    #[test]
    fn profiles_a_kp_program_through_kpc() {
        let Some(kpc) = std::env::var_os("KPC_TEST_KPC") else {
            eprintln!("KPC_TEST_KPC が無いので、実行回数のテストを飛ばす");
            return;
        };
        let dir = std::env::temp_dir().join(format!("acds-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("test")).unwrap();
        std::fs::create_dir_all(dir.join("examples")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let target = Target {
            package: String::new(),
            bin: kp::BIN.to_string(),
            language: Language::Kp,
        };
        let mut langs = LangSettings::default();
        langs.kp.kpc = kpc.to_string_lossy().into_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let channel = Channel::new(|_| Ok(()));
        let run = |input: ProfileInput, limit: Duration| {
            let request = Request {
                dir: &dir,
                target: &target,
                input: &input,
                langs: &langs,
                seed: 7,
                limit,
            };
            profile_target(&request, &cancel, &channel)
        };
        let count = |profiled: &Profiled, line: u32| {
            profiled
                .lines
                .iter()
                .find(|item| item.line == line)
                .map(|item| item.count)
        };
        let limit = Duration::from_secs(10);

        // 2 行目が N 回、3 行目が N² 回、5 行目は通らない。ファイルとケースと生成器で、入力が変わる
        std::fs::write(
            dir.join("main.kp"),
            "read N: int\nfor i in 0..N {\n    for j in 0..N { print(i * j) }\n}\nif N < 0 {\n    print(0)\n}\n",
        )
        .unwrap();
        std::fs::write(dir.join("test/input.txt"), "4\n").unwrap();
        std::fs::write(dir.join("test/sample-1.in"), "10\n").unwrap();
        std::fs::write(dir.join("examples/gen.kp"), "gen {\n    print(6)\n}\n").unwrap();
        for (input, n) in [
            (ProfileInput::File, 4),
            (
                ProfileInput::Case {
                    name: "sample-1".to_string(),
                },
                10,
            ),
            (ProfileInput::Generator, 6),
        ] {
            let finish = run(input, limit);
            let Finish::Profiled(profiled) = &finish else {
                panic!("{finish:?}");
            };
            assert!(profiled.finished);
            assert_eq!(profiled.exit_code, 0);
            assert_eq!(count(profiled, 2), Some(n));
            assert_eq!(count(profiled, 3), Some(n * n));
            assert_eq!(count(profiled, 6), Some(0));
            assert_eq!(count(profiled, 4), None);
        }
        // 通常実行・提出の C++ には触らない
        assert!(!dir.join(kp::GENERATED).exists());

        // 終わらないプログラム：上限で打ち切り、そこまでの回数を返す
        std::fs::write(
            dir.join("main.kp"),
            "x = 0\nwhile true {\n    x = (x * 3 + 1) % 1000003\n}\n",
        )
        .unwrap();
        let finish = run(ProfileInput::File, Duration::from_secs(1));
        let Finish::Profiled(profiled) = &finish else {
            panic!("{finish:?}");
        };
        assert!(!profiled.finished);
        assert!(count(profiled, 3).unwrap() > 1000);

        // 遅い書き方の行が出る（kpc 0.1.13 以上）。軽い 2 行目の操作は出さない
        std::fs::write(
            dir.join("main.kp"),
            "a = [i for i in 0..20000]\nprint(sum(a), 3 in a)\nc = 0\nfor i in 0..40000 {\n    if i in a { c += 1 }\n}\nprint(c)\n",
        )
        .unwrap();
        let finish = run(ProfileInput::File, limit);
        let Finish::Profiled(profiled) = &finish else {
            panic!("{finish:?}");
        };
        let slow: Vec<(u32, &str)> = profiled
            .slow
            .iter()
            .map(|s| (s.line, s.what.as_str()))
            .collect();
        assert_eq!(slow, [(5, "x in a")]);

        // 変換できないプログラム
        std::fs::write(dir.join("main.kp"), "print(1 +)\n").unwrap();
        assert!(matches!(
            run(ProfileInput::File, limit),
            Finish::CompileError
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 本物の kpc と g++ で、watch の変数の移り変わりを記録する（KPC_TEST_KPC を渡したときだけ。0.1.6 以上）
    #[test]
    fn traces_a_kp_program_through_kpc() {
        let Some(kpc) = std::env::var_os("KPC_TEST_KPC") else {
            eprintln!("KPC_TEST_KPC が無いので、移り変わりのテストを飛ばす");
            return;
        };
        let dir = std::env::temp_dir().join(format!("acds-trace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("test")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let target = Target {
            package: String::new(),
            bin: kp::BIN.to_string(),
            language: Language::Kp,
        };
        let mut langs = LangSettings::default();
        langs.kp.kpc = kpc.to_string_lossy().into_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let channel = Channel::new(|_| Ok(()));
        let run = |limit: Duration| {
            let request = Request {
                dir: &dir,
                target: &target,
                input: &ProfileInput::File,
                langs: &langs,
                seed: 7,
                limit,
            };
            match trace_target(&request, &cancel, &channel) {
                Finish::Traced(traced) => *traced,
                finish => panic!("{finish:?}"),
            }
        };
        std::fs::write(dir.join("test/input.txt"), "3\n").unwrap();
        let limit = Duration::from_secs(10);

        std::fs::write(
            dir.join("main.kp"),
            "read N: int\na = [0; N]\nwatch a\nfor i in 0..N { a[i] = i + 5 }\nprint(a)\n",
        )
        .unwrap();
        let traced = run(limit);
        assert_eq!(traced.problem, None);
        assert_eq!(traced.input, "test/input.txt");
        assert!(traced.text.contains(r#""name":"a""#), "{}", traced.text);
        assert!(
            traced.text.contains(r#""value":[5,6,7]"#),
            "{}",
            traced.text
        );
        assert!(traced.text.trim_end().ends_with(r#"{"end":"finished"}"#));

        // 終わらないプログラム：止めるまでの記録が残る
        std::fs::write(
            dir.join("main.kp"),
            "x = 0\nwatch x\nx = 7\ny = 0\nwhile true { y = (y * 3 + 1) % 1000003 }\n",
        )
        .unwrap();
        let traced = run(Duration::from_secs(3));
        assert_eq!(traced.problem.as_deref(), Some("時間切れ"));
        assert!(traced.text.contains(r#""value":7"#), "{}", traced.text);

        // 範囲外の読み書き：そこまでの記録が残る
        std::fs::write(
            dir.join("main.kp"),
            "read N: int\na = [0; N]\nwatch a\na[1] = 4\na[N + 5] = 1\n",
        )
        .unwrap();
        let traced = run(limit);
        assert!(traced.problem.is_some());
        assert!(
            traced.text.contains(r#""value":[0,4,0]"#),
            "{}",
            traced.text
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --profile を知らない古い kpc には、要る版を知らせる
    #[test]
    fn asks_for_a_newer_kpc() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("acds-profile-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("kpc");
        std::fs::write(
            &old,
            "#!/bin/sh\necho '知らないオプション: --profile' >&2\nexit 2\n",
        )
        .unwrap();
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = kp::convert_recording(
            &old,
            &dir,
            "--profile",
            &PROFILE.generated(),
            &Arc::default(),
        )
        .unwrap_err();
        assert!(
            matches!(&error, kp::ConvertError::Failed(message) if message.contains("0.1.6")),
            "{error:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
