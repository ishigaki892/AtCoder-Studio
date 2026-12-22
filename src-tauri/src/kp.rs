// 競プロ専用言語（kp）の設定と場所（Phase 50 作業 1。D-286）
//
// - 変換器 kpc は ac_pgc で作る実行ファイル。アプリには同梱せず、settings.json の kp.kpc に書いたパスを使う
// - kpc の版は、利用者が書いたパスの実行ファイルで決まる。版の確認は作業 2 で決める（kpc に --version がまだ無い）
// - 作業 1 では、場所の確認までを作る。変換・実行・提出・テストの雛形などは、後の作業で足す

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::language::Language;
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
}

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

// 変換した C++ の場所（パッケージの target/ の中。提出のときも同じ場所を使う予定。D-286）
pub const GENERATED: &str = "target/kp/main.cpp";
// 画面に見せるために変換した C++ の場所（パッケージの中。実行のビルドが使うものを書き換えないように分ける。D-287）
const VIEW_DIR: &str = "target/kp/view";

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
pub fn convert_example(kpc: &Path, dir: &Path, name: &str) -> Result<(), ConvertError> {
    let source = example_source(name);
    let text = std::fs::read_to_string(dir.join(&source))
        .map_err(|error| ConvertError::Failed(format!("{source} を読めません：{error}")))?;
    let options: &[&str] = if has_gen(&text) { &["--gen"] } else { &[] };
    convert_file(kpc, dir, options, &source, &example_generated(name))
}

// 画面に見せる C++（場所と中身。D-287）。提出するものと同じ変換。examples/ の生成器は gen ブロックを変換する
pub fn shown_source(kpc: &Path, file: &Path) -> Result<(PathBuf, String), String> {
    let parent = file.parent().ok_or("ファイルの場所が分かりません")?;
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("ファイルの名前を読めません")?;
    let in_examples = parent.file_name().is_some_and(|name| name == "examples");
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
    convert_file(kpc, dir, options, &source, &output)
        .map_err(|error| error.message("kp の変換に失敗しました"))?;
    let path = dir.join(output);
    let content =
        std::fs::read_to_string(&path).map_err(|_| "変換した C++ を読めません".to_string())?;
    Ok((path, content))
}

// kp の sample をテストケースに書き出すときの名前の前置き（`kp-sample-<数字>.in/.out`。Phase 50 作業 3。D-286）
pub const SAMPLE_PREFIX: &str = "kp-sample-";

// kp の sample の書き方（`sample """…""" -> """…"""`）を、入力と期待出力の組にする。
// 三重引用符の中身の先頭の改行 1 つは書き方の改行なので除く。gen・brute は読まない
pub fn sample_cases(source: &str) -> Vec<(String, String)> {
    static SAMPLE: OnceLock<Regex> = OnceLock::new();
    let sample = SAMPLE
        .get_or_init(|| Regex::new(r#"(?s)\bsample\s+"""(.*?)"""\s*->\s*"""(.*?)""""#).unwrap());
    sample
        .captures_iter(source)
        .map(|found| {
            (
                without_first_newline(&found[1]),
                without_first_newline(&found[2]),
            )
        })
        .collect()
}

fn without_first_newline(text: &str) -> String {
    text.strip_prefix('\n').unwrap_or(text).to_string()
}

// main.kp の sample を test/kp-sample-N.in・.out に書き出す（作り直す）。書いた数を返す。
// 書き出すのは kp-sample-N のファイルだけで、ほかのファイルは消さない
pub fn write_sample_cases(dir: &Path) -> Result<usize, String> {
    let source = std::fs::read_to_string(dir.join(SOURCE))
        .map_err(|error| format!("main.kp を読めません：{error}"))?;
    let cases = sample_cases(&source);
    let test = dir.join("test");
    if std::fs::symlink_metadata(&test).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("test/ がリンクなので、kp の sample を書き出しません".to_string());
    }
    std::fs::create_dir_all(&test)
        .map_err(|error| format!("テストケースのフォルダを作れません：{error}"))?;
    // 前に書き出したものを消す（番号が減ったときに古いものが残らないように）
    for entry in std::fs::read_dir(&test).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let generated =
            name.starts_with(SAMPLE_PREFIX) && (name.ends_with(".in") || name.ends_with(".out"));
        if generated && entry.path().is_file() {
            std::fs::remove_file(entry.path())
                .map_err(|error| format!("「{name}」を消せません：{error}"))?;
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
}

impl ConvertError {
    // そのまま見せられる文。診断なら、見出し（title）のあとに並べる
    fn message(self, title: &str) -> String {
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
        }
    }
}

// 変換して、変換した C++ の中身を返す。提出とコピーで同じ（Phase 50 作業 4）。失敗の理由は、そのまま見せられる文にする
pub fn converted_source(kpc: &Path, dir: &Path) -> Result<String, String> {
    convert(kpc, dir, false).map_err(|error| error.message("kp の変換に失敗したので送りません"))?;
    std::fs::read_to_string(dir.join(GENERATED))
        .map_err(|_| "変換した C++ を読めません".to_string())
}

// debug が真なら `kpc build --debug`（#line と、デバッグ用の設定を出す）。偽なら提出用（#line なし）
pub fn convert(kpc: &Path, dir: &Path, debug: bool) -> Result<(), ConvertError> {
    let options: &[&str] = if debug { &["--debug"] } else { &[] };
    convert_file(kpc, dir, options, SOURCE, GENERATED)
}

// kp の 1 ファイルを C++ にする（`kpc build <options> -o <generated> <source>`）。dir はパッケージのディレクトリで、
// source・generated はそこからの相対。出力は作り直す（前の結果を残さない）。変換できないときは、kpc の出力の診断を返す
fn convert_file(
    kpc: &Path,
    dir: &Path,
    options: &[&str],
    source: &str,
    generated: &str,
) -> Result<(), ConvertError> {
    let output = dir.join(generated);
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            ConvertError::Failed(format!("変換の置き場所を作れません：{error}"))
        })?;
    }
    let _ = std::fs::remove_file(&output);
    let run = std::process::Command::new(kpc)
        .current_dir(dir)
        .arg("build")
        .args(options)
        .args(["-o", generated, source])
        .output()
        .map_err(|error| ConvertError::Failed(format!("kpc を動かせません：{error}")))?;
    let text = String::from_utf8_lossy(&run.stderr).into_owned();
    if run.status.success() && output.is_file() {
        return Ok(());
    }
    let items = parse_diagnostics(&text);
    if items.is_empty() {
        let head: String = text.lines().take(5).collect::<Vec<_>>().join("\n");
        return Err(ConvertError::Failed(format!(
            "kpc が変換できませんでした（{}）：{head}",
            run.status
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_setting_when_kpc_is_empty() {
        let error = find_kpc(&KpSettings::default()).unwrap_err();
        assert!(error.contains("kp.kpc"));
        let blank = KpSettings {
            kpc: "   ".to_string(),
        };
        assert!(find_kpc(&blank).is_err());
    }

    #[test]
    fn reports_a_missing_kpc_with_its_path() {
        let missing = KpSettings {
            kpc: "/nonexistent/kpc-for-test".to_string(),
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

    // 変換した C++ を返す（提出とコピーで使う）。kpc は KPC_TEST_KPC で渡したときだけ動かす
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
        let source = converted_source(std::path::Path::new(&kpc), &dir).unwrap();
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
        std::fs::write(dir.join(SOURCE), "print(N +)\n").unwrap();
        let error = shown_source(kpc, &dir.join(SOURCE)).unwrap_err();
        assert!(error.starts_with("kp の変換に失敗しました"), "{error}");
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
        let _ = std::fs::remove_dir_all(&dir);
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
        };
        assert_eq!(find_kpc(&settings).unwrap(), exe);
    }
}
