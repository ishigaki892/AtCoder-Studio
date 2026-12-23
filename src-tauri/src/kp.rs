// 競プロ専用言語（kp）の設定と場所（Phase 50 作業 1。D-286）
//
// - 変換器 kpc は ac_pgc で作る実行ファイル。アプリには同梱せず、settings.json の kp.kpc に書いたパスを使う
// - kpc の版は、利用者が書いたパスの実行ファイルで決まる。版の確認は作業 2 で決める（kpc に --version がまだ無い）
// - 作業 1 では、場所の確認までを作る。変換・実行・提出・テストの雛形などは、後の作業で足す

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use regex::Regex;
use serde::Serialize;

use crate::language::Language;
use crate::process::{self, Limits, OUTPUT_LIMIT, Outcome};
use crate::run::Diagnostic;
use crate::toolchain::Target;

// 言語のソース（パッケージの直下）
pub const SOURCE: &str = "main.kp";

// 実行の対象の名前（バイナリ。C++ と同じく main の 1 つだけ）
pub const BIN: &str = "main";

// settings.json の kp の欄（D-286）。kpc は空なら使えない（探さない。同梱しないため）
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KpSettings {
    pub kpc: String,
    // サンプルテストのあとに、検査付きでも動かすか（settings.json の problem.kpCheck。D-295）。kp の欄にはない
    #[serde(skip)]
    pub check: bool,
}

// 1 つのファイルの変換にかける時間の上限。ふつうは 1 秒もかからない。終わらない kpc を待ち続けない（E-5）
const CONVERT_TIME_LIMIT: Duration = Duration::from_secs(30);

pub const KPC_HINT: &str = "settings.json の kp.kpc に、変換器 kpc の実行ファイルのパスを書いてください（ac_pgc で `cargo build --release` して作る kpc）";

// main.kp のあるパッケージの中のファイルを、kp の対象にする（C++ と同じ。D-204）
pub fn target_in_package(root: &Path, dir: &Path, file: &Path) -> Option<Target> {
    let own = file == dir.join(SOURCE) || file.starts_with(dir.join("test"));
    if !own {
        return None;
    }
    let relative = dir.strip_prefix(root).ok()?;
    Some(Target {
        package: relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        bin: BIN.to_string(),
        language: Language::Kp,
    })
}

// 使う kpc の場所。空なら設定が要ると知らせる。ファイルがなければ、そのパスを示す
pub fn find_kpc(settings: &KpSettings) -> Result<PathBuf, String> {
    let path = settings.kpc.trim();
    if path.is_empty() {
        return Err(format!("kpc が設定されていません。{KPC_HINT}"));
    }
    let path = PathBuf::from(path);
    if !is_file(&path) {
        return Err(format!(
            "kpc が見つかりません（{}）。{KPC_HINT}",
            path.display()
        ));
    }
    Ok(path)
}

fn is_file(path: &Path) -> bool {
    path.is_file()
}

// kpc の出すデバッグ用の設定（step で kp の補助関数に入らない）。変換した C++ と同じ場所に出る（Phase 50 作業 5。D-286）
pub fn debug_settings(dir: &Path) -> PathBuf {
    dir.join(format!("{GENERATED}.lldbinit"))
}

// ライブラリの挿入は、kp では対象外（D-286）
pub const NO_LIBRARY: &str = "競プロ専用言語（kp）には、ライブラリの挿入はありません";

// 実行・テストのために変換した C++ の場所（パッケージの target/ の中。D-286）
pub const GENERATED: &str = "target/kp/main.cpp";
// 画面に見せるために変換した C++ の場所（パッケージの中。実行のビルドが使うものを書き換えないように分ける。D-287）
const VIEW_DIR: &str = "target/kp/view";
// 検査付きの実行（Phase 54。D-294）の C++ と実行ファイル。通常実行・デバッグ・提出のものとは分ける
pub const CHECKED_GENERATED: &str = "target/kp/checked/main.cpp";
pub const CHECKED_EXECUTABLE: &str = "target/kp/checked/main";
// 提出のために変換した C++ の場所。実行のビルドの途中で提出しても、ビルドが使うものを書き換えないように分ける（E-25）
const SUBMIT_GENERATED: &str = "target/kp/submit/main.cpp";

// examples/ の .kp の名前（拡張子を除く。名前の順）。ランダムテストの生成器・愚直解に使う（C++ と同じ。D-287）
pub fn example_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("examples"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_suffix(".kp")
                .filter(|stem| !stem.is_empty())
                .map(str::to_string)
        })
        .collect();
    names.sort();
    names
}

// examples/<名前>.kp と、変換した C++ の場所（どちらもパッケージからの相対）
pub fn example_source(name: &str) -> String {
    format!("examples/{name}.kp")
}

pub fn example_generated(name: &str) -> String {
    format!("target/kp/examples/{name}.cpp")
}

// gen ブロックのあるファイルか。kpc が seed（1 つ目の引数）を受け取るのは、gen ブロックのプログラム（--gen）だけ
fn has_gen(source: &str) -> bool {
    static GEN: OnceLock<Regex> = OnceLock::new();
    GEN.get_or_init(|| Regex::new(r"(?m)^gen\s*\{").unwrap())
        .is_match(source)
}

// examples/ の .kp を C++ にする。生成器（gen ブロックだけを書くファイル）は gen ブロックを変換する
pub fn convert_example(
    kpc: &Path,
    dir: &Path,
    name: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<(), ConvertError> {
    let source = example_source(name);
    let text = std::fs::read_to_string(dir.join(&source))
        .map_err(|error| ConvertError::Failed(format!("{source} を読めません：{error}")))?;
    let options: &[&str] = if has_gen(&text) { &["--gen"] } else { &[] };
    convert_file(kpc, dir, options, &source, &example_generated(name), cancel)
}

// 1 つの .kp を変換した C++（場所と中身。D-287）。「C++ を見る」と「コードをコピー」に使う。提出するものと同じ変換。examples/ の生成器は gen ブロックを変換する
pub fn shown_source(kpc: &Path, file: &Path) -> Result<(PathBuf, String), String> {
    let parent = file.parent().ok_or("ファイルの場所が分かりません")?;
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("ファイルの名前を読めません")?;
    // examples という名前のパッケージ（main.kp が中にあり、1 つ上にはない）は、パッケージの examples/ ではない（E-26）
    let in_examples = parent.file_name().is_some_and(|name| name == "examples")
        && (parent.with_file_name(SOURCE).is_file() || !parent.join(SOURCE).is_file());
    let (dir, source) = match parent.parent() {
        Some(dir) if in_examples => (dir, format!("examples/{name}")),
        _ => (parent, name.to_string()),
    };
    let text = std::fs::read_to_string(file).map_err(|_| format!("{name} を読めません"))?;
    let options: &[&str] = if in_examples && has_gen(&text) {
        &["--gen"]
    } else {
        &[]
    };
    let stem = name.strip_suffix(".kp").unwrap_or(name);
    let output = format!("{VIEW_DIR}/{stem}.cpp");
    static VIEW: Mutex<()> = Mutex::new(());
    let content = convert_and_read(&VIEW, kpc, dir, options, &source, &output)
        .map_err(|error| error.message("kp の変換に失敗しました"))?;
    Ok((dir.join(output), content))
}

// 変換して、できた C++ を読む。同じ置き場所を使う変換が重ならないように、読み終わるまで lock を持つ（E-25）
fn convert_and_read(
    lock: &Mutex<()>,
    kpc: &Path,
    dir: &Path,
    options: &[&str],
    source: &str,
    output: &str,
) -> Result<String, ConvertError> {
    // 守っているのはファイルだけなので、前の変換が panic していても続ける
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    convert_file(kpc, dir, options, source, output, &Arc::default())?;
    std::fs::read_to_string(dir.join(output))
        .map_err(|_| ConvertError::Failed("変換した C++ を読めません".to_string()))
}

// kp の sample をテストケースに書き出すときの名前の前置き（`kp-sample-<数字>.in/.out`。Phase 50 作業 3。D-286）
pub const SAMPLE_PREFIX: &str = "kp-sample-";

// kp の sample（`sample """…""" -> """…"""`・`sample "…" -> "…"`）を、入力と期待出力の組にする。kpc と同じく、
// 語の間の空白はなくてもよく、コメントを挟んでもよい。コメントと文字列の中の sample は数えない（E-9・E-10）。gen・brute は読まない
pub fn sample_cases(source: &str) -> Vec<(String, String)> {
    static SAMPLE: OnceLock<Regex> = OnceLock::new();
    let sample = SAMPLE.get_or_init(|| Regex::new(r"\bsample\b").unwrap());
    let masked = crate::input_kp::mask(source);
    sample
        .find_iter(&masked)
        .filter_map(|found| {
            let (input, rest) = string_literal(skip_gap(&source[found.end()..]))?;
            let (output, _) = string_literal(skip_gap(skip_gap(rest).strip_prefix("->")?))?;
            Some((input, output))
        })
        .collect()
}

// 先頭の空白・改行とコメント（ブロックは入れ子にできる）を除く
fn skip_gap(text: &str) -> &str {
    let mut rest = text.trim_start();
    loop {
        if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |n| &rest[n..]);
        } else if rest.starts_with("/*") {
            let mut depth = 0;
            let mut end = rest.len();
            let mut at = 0;
            while let Some(n) = rest[at..].find(['/', '*']) {
                at += n;
                if rest[at..].starts_with("/*") {
                    depth += 1;
                    at += 2;
                } else if rest[at..].starts_with("*/") {
                    depth -= 1;
                    at += 2;
                    if depth == 0 {
                        end = at;
                        break;
                    }
                } else {
                    at += 1;
                }
            }
            rest = &rest[end..];
        } else {
            return rest;
        }
        rest = rest.trim_start();
    }
}

// 先頭の文字列の中身と、その後ろ。`"""…"""` は書いたとおりで、先頭の改行 1 つは書き方の改行なので除く。
// `"…"` は 1 行で、kpc と同じエスケープを戻す
fn string_literal(text: &str) -> Option<(String, &str)> {
    if let Some(body) = text.strip_prefix("\"\"\"") {
        let end = body.find("\"\"\"")?;
        return Some((without_first_newline(&body[..end]), &body[end + 3..]));
    }
    let body = text.strip_prefix('"')?;
    let mut value = String::new();
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((value, &body[at + 1..])),
            '\n' => return None,
            '\\' => value.push(match chars.next()?.1 {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '0' => '\0',
                c @ ('\\' | '"' | '\'') => c,
                _ => return None,
            }),
            c => value.push(c),
        }
    }
    None
}

fn without_first_newline(text: &str) -> String {
    text.strip_prefix('\n').unwrap_or(text).to_string()
}

// IDE が書き出した sample のファイル（`kp-sample-<数字>.in`・`.out`）の名前か。`kp-sample-memo.in` などは利用者のもの（E-4）
fn is_sample_file(name: &str) -> bool {
    name.strip_prefix(SAMPLE_PREFIX)
        .and_then(|rest| {
            rest.strip_suffix(".in")
                .or_else(|| rest.strip_suffix(".out"))
        })
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

// main.kp の sample を、テストケースのフォルダ（test/。test/main/ があればそちら。E-11）の kp-sample-N.in・.out に
// 書き出す（作り直す）。書いた数を返す。書き出すのは kp-sample-N のファイルだけで、ほかのファイルは消さない
pub fn write_sample_cases(dir: &Path) -> Result<usize, String> {
    let source = std::fs::read_to_string(dir.join(SOURCE))
        .map_err(|error| format!("main.kp を読めません：{error}"))?;
    let cases = sample_cases(&source);
    let is_link = |path: &Path| {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
    };
    let direct = dir.join("test");
    if is_link(&direct) {
        return Err("test/ がリンクなので、kp の sample を書き出しません".to_string());
    }
    let test = crate::toolchain::test_dir(dir, &[BIN.to_string()], BIN)
        .dir
        .unwrap_or_else(|| direct.clone());
    if is_link(&test) {
        return Err(format!(
            "test/{BIN}/ がリンクなので、kp の sample を書き出しません"
        ));
    }
    std::fs::create_dir_all(&test)
        .map_err(|error| format!("テストケースのフォルダを作れません：{error}"))?;
    // 前に書き出したものを消す（番号が減ったときに古いものが残らないように）。test/main/ を使うときは、前に test/ の直下に
    // 書き出したものも消す
    let mut folders = vec![&test];
    if test != direct {
        folders.push(&direct);
    }
    for folder in folders {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_sample_file(&name) && entry.path().is_file() {
                std::fs::remove_file(entry.path())
                    .map_err(|error| format!("「{name}」を消せません：{error}"))?;
            }
        }
    }
    for (index, (input, output)) in cases.iter().enumerate() {
        for (extension, text) in [("in", input), ("out", output)] {
            let name = format!("{SAMPLE_PREFIX}{}.{extension}", index + 1);
            let mut body = text.clone();
            if !body.is_empty() && !body.ends_with('\n') {
                body.push('\n');
            }
            std::fs::write(test.join(&name), body)
                .map_err(|error| format!("「{name}」を書けません：{error}"))?;
        }
    }
    Ok(cases.len())
}

// kpc の失敗。診断（kpc の出力の見出し行から作る）か、そのほかの失敗（kpc が動かない・診断がない）
#[derive(Debug)]
pub enum ConvertError {
    Diagnostics {
        items: Vec<Diagnostic>,
        output: String,
    },
    Failed(String),
    // 「停止」で止めた
    Stopped,
}

impl ConvertError {
    // そのまま見せられる文。診断なら、見出し（title）のあとに並べる
    pub(crate) fn message(self, title: &str) -> String {
        match self {
            ConvertError::Diagnostics { items, .. } => format!(
                "{title}：\n{}",
                items
                    .iter()
                    .map(|item| item.rendered.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            ConvertError::Failed(message) => message,
            ConvertError::Stopped => "変換を止めました".to_string(),
        }
    }
}

// 変換して、変換した C++ の中身を返す。提出に使う（Phase 50 作業 4。コピーは、開いているファイルを変換する shown_source）。失敗の理由は、そのまま見せられる文にする
pub fn converted_source(kpc: &Path, dir: &Path) -> Result<String, String> {
    static SUBMIT: Mutex<()> = Mutex::new(());
    convert_and_read(&SUBMIT, kpc, dir, &[], SOURCE, SUBMIT_GENERATED)
        .map_err(|error| error.message("kp の変換に失敗したので送りません"))
}

// debug が真なら `kpc build --debug`（#line と、デバッグ用の設定を出す）。偽なら提出用（#line なし）
pub fn convert(
    kpc: &Path,
    dir: &Path,
    debug: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<(), ConvertError> {
    let options: &[&str] = if debug { &["--debug"] } else { &[] };
    convert_file(kpc, dir, options, SOURCE, GENERATED, cancel)
}

// 実行時の検査を付けた C++ にする（`kpc build --debug`。検査付きの実行。D-294）
pub fn convert_checked(
    kpc: &Path,
    dir: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<(), ConvertError> {
    convert_file(kpc, dir, &["--debug"], SOURCE, CHECKED_GENERATED, cancel)
}

// 行ごとの実行回数を数える C++（`kpc build --profile`。D-290）か、watch の変数を記録する C++（`--trace`。D-291）にする。
// どちらの指定も kpc 0.1.6 から
pub fn convert_recording(
    kpc: &Path,
    dir: &Path,
    option: &str,
    generated: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<(), ConvertError> {
    convert_file(kpc, dir, &[option], SOURCE, generated, cancel).map_err(|error| match error {
        ConvertError::Failed(message) if message.contains("知らないオプション") => {
            ConvertError::Failed(
                "この kpc では、実行回数や変数の移り変わりを見られません。kpc 0.1.6 以上が要ります（kp.kpc の kpc を新しくしてください）"
                    .to_string(),
            )
        }
        error => error,
    })
}

// kp の 1 ファイルを C++ にする（`kpc build <options> -o <generated> <source>`）。dir はパッケージのディレクトリで、
// source・generated はそこからの相対。出力は作り直す（前の結果を残さない）。変換できないときは、kpc の出力の診断を返す。
// cancel が true になるか、CONVERT_TIME_LIMIT を過ぎたら止める
fn convert_file(
    kpc: &Path,
    dir: &Path,
    options: &[&str],
    source: &str,
    generated: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<(), ConvertError> {
    let output = dir.join(generated);
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            ConvertError::Failed(format!("変換の置き場所を作れません：{error}"))
        })?;
    }
    let _ = std::fs::remove_file(&output);
    let mut command = std::process::Command::new(kpc);
    command
        .current_dir(dir)
        .arg("build")
        .args(options)
        .args(["-o", generated, source]);
    let limits = Limits {
        time: Some(CONVERT_TIME_LIMIT),
        output: OUTPUT_LIMIT,
        memory: None,
    };
    let run = process::run(command, None, &limits, cancel, |_, _| {})
        .map_err(|error| ConvertError::Failed(format!("kpc を動かせません：{error}")))?;
    let text = String::from_utf8_lossy(&run.stderr).into_owned();
    let status = match run.outcome {
        Outcome::Exited(0) if output.is_file() => return Ok(()),
        Outcome::Exited(code) => format!("終了コード {code}"),
        Outcome::Signaled(signal) => format!("シグナル {signal}"),
        Outcome::Stopped => return Err(ConvertError::Stopped),
        Outcome::TimedOut => {
            return Err(ConvertError::Failed(format!(
                "kpc の変換が {} 秒で終わらないので止めました",
                CONVERT_TIME_LIMIT.as_secs()
            )));
        }
        Outcome::OutputLimit(_) => {
            return Err(ConvertError::Failed(
                "kpc の出力が多すぎるので止めました".to_string(),
            ));
        }
    };
    let items = parse_diagnostics(&text);
    if items.is_empty() {
        let head: String = text.lines().take(5).collect::<Vec<_>>().join("\n");
        return Err(ConvertError::Failed(format!(
            "kpc が変換できませんでした（{status}）：{head}"
        )));
    }
    Err(ConvertError::Diagnostics {
        items,
        output: text,
    })
}

// kpc の出力のうち、見出し行（`main.kp:2:10: エラー[P0001]: …`）から診断を作る。続く行は同じ診断の本文
pub fn parse_diagnostics(output: &str) -> Vec<Diagnostic> {
    static HEADER: OnceLock<Regex> = OnceLock::new();
    let header = HEADER
        .get_or_init(|| Regex::new(r"^(.+?):(\d+):\d+: (エラー|警告|注意)\[\w+\]: (.*)$").unwrap());
    let mut items: Vec<Diagnostic> = Vec::new();
    for line in output.lines() {
        if let Some(found) = header.captures(line) {
            items.push(Diagnostic {
                level: if &found[3] == "エラー" {
                    "error"
                } else {
                    "warning"
                }
                .to_string(),
                message: found[4].to_string(),
                rendered: line.to_string(),
                file: Some(found[1].to_string()),
                line: found[2].parse().ok(),
            });
        } else if let Some(last) = items.last_mut() {
            last.rendered.push('\n');
            last.rendered.push_str(line);
        }
    }
    items
}

// 検査付きの実行で止まった理由（D-294）。line・column は main.kp の位置（1 始まり）
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeError {
    // 番号（X0001 など）
    pub code: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
}

// kpc の検査が止めたときの終了コード
const CHECK_FAILED: i32 = 101;

// 検査が標準エラーに書いた理由（`main.kp:5:10: 実行時エラー[X0001]: …`）を読む。書いてすぐ終わるので、最後のものを使う。
// 終了コードが違えば、利用者のプログラムが同じ形の行を書いただけなので、理由とみなさない
pub fn runtime_error(outcome: Outcome, stderr: &[u8]) -> Option<RuntimeError> {
    static LINE: OnceLock<Regex> = OnceLock::new();
    if outcome != Outcome::Exited(CHECK_FAILED) {
        return None;
    }
    let pattern = LINE.get_or_init(|| {
        Regex::new(r"^main\.kp:(\d+):(\d+): 実行時エラー\[(\w+)\]: (.*)$").unwrap()
    });
    let text = String::from_utf8_lossy(stderr);
    let found = text.lines().rev().find_map(|line| pattern.captures(line))?;
    Some(RuntimeError {
        code: found[3].to_string(),
        line: found[1].parse().ok()?,
        column: found[2].parse().ok()?,
        message: found[4].to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_setting_when_kpc_is_empty() {
        let error = find_kpc(&KpSettings::default()).unwrap_err();
        assert!(error.contains("kp.kpc"));
        let blank = KpSettings {
            kpc: "   ".to_string(),
            ..KpSettings::default()
        };
        assert!(find_kpc(&blank).is_err());
    }

    #[test]
    fn reports_a_missing_kpc_with_its_path() {
        let missing = KpSettings {
            kpc: "/nonexistent/kpc-for-test".to_string(),
            ..KpSettings::default()
        };
        let error = find_kpc(&missing).unwrap_err();
        assert!(error.contains("/nonexistent/kpc-for-test"));
    }

    #[test]
    fn reads_kpc_diagnostics() {
        let output = "main.kp:2:10: エラー[P0001]: 式が必要（`)` がある）\n  |\n2 | print(N +)\n  |          ^\n";
        let items = parse_diagnostics(output);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].level, "error");
        assert_eq!(items[0].message, "式が必要（`)` がある）");
        assert_eq!(items[0].file.as_deref(), Some("main.kp"));
        assert_eq!(items[0].line, Some(2));
        assert!(items[0].rendered.contains("print(N +)"));
        // 見出しがなければ診断はない
        assert!(parse_diagnostics("kpc: 何か\n").is_empty());
    }

    #[test]
    fn reads_the_reason_of_a_failed_check() {
        let stderr = "main.kp:1:1: 警告[X1002]: 深い\nmain.kp:5:10: 実行時エラー[X0001]: 添字 3 が範囲外です (len = 3)\n";
        let error = runtime_error(Outcome::Exited(101), stderr.as_bytes()).unwrap();
        assert_eq!(
            (error.code.as_str(), error.line, error.column),
            ("X0001", 5, 10)
        );
        assert_eq!(error.message, "添字 3 が範囲外です (len = 3)");
        // 検査で止まっていないとき・理由の行がないとき
        assert_eq!(runtime_error(Outcome::Exited(0), stderr.as_bytes()), None);
        assert_eq!(
            runtime_error(Outcome::Signaled(11), stderr.as_bytes()),
            None
        );
        assert_eq!(runtime_error(Outcome::Exited(101), b"panic\n"), None);
    }

    // 変換した C++ を返す（提出で使う）。kpc は KPC_TEST_KPC で渡したときだけ動かす
    #[test]
    fn returns_the_converted_cpp() {
        let Some(kpc) = std::env::var_os("KPC_TEST_KPC") else {
            eprintln!("KPC_TEST_KPC が無いので、kp の変換のテストを飛ばす");
            return;
        };
        let dir =
            std::env::temp_dir().join(format!("atcoder-studio-kp-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SOURCE), "read N: int\nprint(N)\n").unwrap();
        // 実行のビルドが使う C++ は書き換えない（E-25）
        std::fs::create_dir_all(dir.join("target/kp")).unwrap();
        std::fs::write(dir.join(GENERATED), "build\n").unwrap();
        let source = converted_source(std::path::Path::new(&kpc), &dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(GENERATED)).unwrap(),
            "build\n"
        );
        assert!(source.contains("int main()"));
        // 元の kp の文が、コメントとして残っている
        assert!(source.contains("// print(N)"));
        std::fs::write(dir.join(SOURCE), "read N: int\nprint(N +)\n").unwrap();
        let error = converted_source(std::path::Path::new(&kpc), &dir).unwrap_err();
        assert!(error.contains("エラー[P0001]"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 画面に見せる C++ は、実行のビルドが使う target/kp/main.cpp を書き換えない（D-287）
    #[test]
    fn shows_the_converted_cpp_without_touching_the_build() {
        let Some(kpc) = std::env::var_os("KPC_TEST_KPC") else {
            eprintln!("KPC_TEST_KPC が無いので、kp の表示のテストを飛ばす");
            return;
        };
        let kpc = Path::new(&kpc);
        let dir =
            std::env::temp_dir().join(format!("atcoder-studio-kp-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("examples")).unwrap();
        std::fs::create_dir_all(dir.join("target/kp")).unwrap();
        std::fs::write(dir.join(GENERATED), "build\n").unwrap();
        std::fs::write(dir.join(SOURCE), "read N: int\nprint(N)\n").unwrap();
        std::fs::write(
            dir.join("examples/gen.kp"),
            "gen {\n    print(rand(1, 5))\n}\n",
        )
        .unwrap();
        let (path, source) = shown_source(kpc, &dir.join(SOURCE)).unwrap();
        assert_eq!(path, dir.join("target/kp/view/main.cpp"));
        assert!(source.contains("int main()"));
        assert_eq!(
            std::fs::read_to_string(dir.join(GENERATED)).unwrap(),
            "build\n"
        );
        // 生成器は gen ブロックを変換する（seed の引数を読む main になる）
        let (_, source) = shown_source(kpc, &dir.join("examples/gen.kp")).unwrap();
        assert!(source.contains("argv[1]"));
        // main.kp でないファイルは、そのファイルを変換する（「コードをコピー」。E-6）
        std::fs::write(dir.join("other.kp"), "print(12345)\n").unwrap();
        std::fs::write(dir.join("examples/naive.kp"), "print(67890)\n").unwrap();
        for (name, text) in [("other.kp", "12345"), ("examples/naive.kp", "67890")] {
            let (_, source) = shown_source(kpc, &dir.join(name)).unwrap();
            assert!(source.contains(&format!("// print({text})")), "{name}");
        }
        assert!(!dir.join("examples/target").exists());
        // 続けて押しても、互いの C++ を消さない（E-25）
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let (_, source) = shown_source(kpc, &dir.join(SOURCE)).unwrap();
                    assert!(source.contains("int main()"));
                });
            }
        });
        // examples という名前のパッケージは、その中に置く（E-26）
        let package = dir.join("contest/examples");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join(SOURCE), "print(1)\n").unwrap();
        let (path, _) = shown_source(kpc, &package.join(SOURCE)).unwrap();
        assert_eq!(path, package.join("target/kp/view/main.cpp"));
        assert!(!dir.join("contest/target").exists());
        std::fs::write(dir.join(SOURCE), "print(N +)\n").unwrap();
        let error = shown_source(kpc, &dir.join(SOURCE)).unwrap_err();
        assert!(error.starts_with("kp の変換に失敗しました"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 終わらない kpc を「停止」で止められる（E-5）。子のプロセスも残さない
    #[test]
    fn stops_a_converter_that_does_not_end() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::atomic::Ordering;
        let dir =
            std::env::temp_dir().join(format!("atcoder-studio-kp-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let kpc = dir.join("kpc");
        std::fs::write(&kpc, "#!/bin/sh\nsleep 25\n").unwrap();
        std::fs::set_permissions(&kpc, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let started = std::time::Instant::now();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            stop.store(true, Ordering::SeqCst);
        });
        let result = convert(&kpc, &dir, false, &cancel);
        stopper.join().unwrap();
        assert!(matches!(result, Err(ConvertError::Stopped)));
        assert!(started.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_sample_blocks_as_cases() {
        let source = "read N: int\nprint(N)\n\nsample \"\"\"\n3\n\"\"\" -> \"\"\"\n3\n\"\"\"\n\ngen {\n    print(1)\n}\nsample \"\"\"\n4\n\"\"\" -> \"\"\"\n4\n\"\"\"\n";
        assert_eq!(
            sample_cases(source),
            vec![
                ("3\n".to_string(), "3\n".to_string()),
                ("4\n".to_string(), "4\n".to_string()),
            ]
        );
        // 書き方の改行の前後は、そのまま（先頭の改行 1 つだけを除く）
        assert_eq!(
            sample_cases("sample \"\"\"\n\n5\"\"\" -> \"\"\"6\"\"\""),
            vec![("\n5".to_string(), "6".to_string())]
        );
        assert!(sample_cases("print(1)\n").is_empty());
    }

    #[test]
    fn writes_only_its_own_case_files() {
        let dir =
            std::env::temp_dir().join(format!("atcoder-studio-kp-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("test")).unwrap();
        std::fs::write(dir.join(SOURCE), "sample \"\"\"\n1\n\"\"\" -> \"\"\"\n2\n\"\"\"\nsample \"\"\"\n3\n\"\"\" -> \"\"\"\n4\n\"\"\"\n").unwrap();
        // 前の書き出し（もう要らない番号）と、利用者のファイルを用意する
        std::fs::write(dir.join("test/kp-sample-9.in"), "old\n").unwrap();
        std::fs::write(dir.join("test/sample-1.in"), "AtCoder\n").unwrap();
        assert_eq!(write_sample_cases(&dir), Ok(2));
        assert_eq!(
            std::fs::read_to_string(dir.join("test/kp-sample-1.in")).unwrap(),
            "1\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("test/kp-sample-1.out")).unwrap(),
            "2\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("test/kp-sample-2.out")).unwrap(),
            "4\n"
        );
        assert!(!dir.join("test/kp-sample-9.in").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("test/sample-1.in")).unwrap(),
            "AtCoder\n"
        );
        // 数字でない名前は利用者のファイルなので、消さない（E-4）
        std::fs::write(dir.join("test/kp-sample-memo.in"), "memo\n").unwrap();
        // test/main/ があれば、そちらに書き出し、前に test/ の直下に書き出したものは消す（E-11）
        std::fs::create_dir_all(dir.join("test/main")).unwrap();
        assert_eq!(write_sample_cases(&dir), Ok(2));
        assert!(dir.join("test/main/kp-sample-2.in").is_file());
        assert!(!dir.join("test/kp-sample-2.in").exists());
        assert!(dir.join("test/kp-sample-memo.in").is_file());
        assert!(dir.join("test/sample-1.in").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // kpc が受け付ける書き方を読む（E-10）。コメントと文字列の中のものは読まない（E-9）
    #[test]
    fn reads_samples_as_kpc_does() {
        let case = |input: &str, output: &str| vec![(input.to_string(), output.to_string())];
        for (source, expected) in [
            (
                "sample\"\"\"\n1\n\"\"\"->\"\"\"\n2\n\"\"\"\n",
                case("1\n", "2\n"),
            ),
            (
                "sample /* a /* b */ */ \"\"\"1\"\"\" /* x */ -> // y\n\"\"\"2\"\"\"\n",
                case("1", "2"),
            ),
            (
                "sample \"1 2\\n\\\"a\\\"\" -> \"3\"\n",
                case("1 2\n\"a\"", "3"),
            ),
            (
                "// sample \"\"\"\n// 1\n// \"\"\" -> \"\"\"\n// 2\n// \"\"\"\nprint(1)\n",
                Vec::new(),
            ),
            (
                "/* sample \"\"\"1\"\"\" -> \"\"\"2\"\"\" */\nlet s = \"sample \"\n",
                Vec::new(),
            ),
            ("sample = 3\nsamples \"1\" -> \"2\"\n", Vec::new()),
        ] {
            assert_eq!(sample_cases(source), expected, "{source}");
        }
    }

    #[test]
    fn targets_only_the_package_source_and_its_tests() {
        let root = Path::new("/work");
        let dir = Path::new("/work/abc480/a");
        let target = target_in_package(root, dir, &dir.join(SOURCE)).unwrap();
        assert_eq!(target.package, "abc480/a");
        assert_eq!(target.bin, BIN);
        assert_eq!(target.language, Language::Kp);
        assert!(target_in_package(root, dir, &dir.join("test/sample-1.in")).is_some());
        assert!(target_in_package(root, dir, &dir.join("main.cpp")).is_none());
    }

    #[test]
    fn finds_an_existing_file() {
        let exe = std::env::current_exe().unwrap();
        let settings = KpSettings {
            kpc: format!(" {} ", exe.display()),
            ..KpSettings::default()
        };
        assert_eq!(find_kpc(&settings).unwrap(), exe);
    }
}
