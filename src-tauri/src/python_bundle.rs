// Python の自作のモジュールの展開（Phase 30 作業 1。D-249・D-252。Windows 版で新しく書いた。元の版のコードは写していない）
//
// - 提出と「コードをコピー」のとき、main.py が import する自作のモジュールを、main.py に埋め込む
// - 探すのは、処理系に渡す小さな道具（python_bundle.py）。ast で import を読み、importlib の PathFinder に探す場所を渡して見つける。
//   利用者のコードは動かさない。探す順は main.py のフォルダ → libraries/python（手元の実行と同じ）
// - 標準ライブラリ・ジャッジのパッケージと同じ名前、ソースでないもの（.pyd など）、本当の場所が 2 つのフォルダの外のものは入れない
//   （submit.rs が注意を出す）。本当の場所は、道具の中で見て、Rust でも canonicalize してもう一度見る
// - 埋め込む所は docstring と `from __future__` の後ろ。sys.meta_path に足した finder が読ませる。`__file__` は `<名前>`
// - 埋め込む文字列は、読みやすい複数行の形。できあがったものをもう一度読んで、元のソースに戻ることを毎回確かめる（計画書 12 章の足す条件 c）
// - 受け渡しは、標準入力がバイト（UTF-8 の JSON）、答えが ASCII だけの JSON（パソコンの言語の設定に左右されない。足す条件 e）。
//   道具の文も ASCII だけにし、日本語の目印はここから渡す
// - 表示の名前・目印のコメント・エラーの文に、絶対パスを入れない（提出のコードは、コンテストのあと公開されるため）

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::process::{Limits, OUTPUT_LIMIT, Outcome};
use crate::python::{Interpreter, SOURCE};

// 自作のモジュールの置き場所（アプリのフォルダの中）
pub const LIBRARY_DIR: &str = "libraries/python";

// 処理系に渡す道具（-c で渡すので、命令の長さの上限〔Windows は 32,767 字〕より十分短くする。テストで見る）
const TOOL: &str = include_str!("python_bundle.py");

// 道具と、送る前の構文の確かめの時間の上限（F15 の 11）
const TOOL_LIMIT: Duration = Duration::from_secs(60);

// 1 つのモジュールの大きさの上限（提出の上限と同じ。これより大きいものは、展開しても送れない）
const MODULE_LIMIT: usize = 512 * 1024;

// 目印のコメント（{} は一番上のモジュールの名前）
const BEGIN: &str = "# ---- 展開：自作のモジュール（{}）----";
const END: &str = "# ---- 展開ここまで ----";

// libraries/python（なければ None）
pub fn library_dir(app_dir: &Path) -> Option<PathBuf> {
    let dir = app_dir.join(LIBRARY_DIR);
    dir.is_dir().then_some(dir)
}

// libraries/python を、なければ作る
pub fn ensure_library_dir(app_dir: &Path) -> Result<PathBuf, String> {
    let dir = app_dir.join(LIBRARY_DIR);
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("ライブラリのフォルダを作れません：{error}"))?;
    Ok(dir)
}

// 埋め込んだモジュール
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    // import の名前（「mylib.seg」の形）
    pub name: String,
    // 表示の名前（main.py のフォルダからの相対か、「libraries/python/…」。区切りは `/`）
    pub file: String,
    // 更新時刻（UNIX 時間のミリ秒）。読めない・`__init__.py` のないフォルダなら None
    pub modified_ms: Option<u64>,
}

impl Module {
    // 確認のダイアログに出す名前（「mylib（libraries/python/mylib/__init__.py）」の形。フルパスは出さない）
    pub fn label(&self) -> String {
        format!("{}（{}）", self.name, self.file)
    }
}

// 埋め込まなかった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    // main.py の相対の import（from . import x）
    Relative,
    // 標準ライブラリと同じ名前
    Standard,
    // ジャッジのパッケージと同じ名前
    Judge,
    // ソースでない（.pyd・.so・.pyc）
    Binary,
    // 本当の場所が、main.py のフォルダと libraries/python の外
    Outside,
    // 自作のパッケージの中に見つからない
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Skipped {
    // import の名前（Relative は「.」）
    pub name: String,
    pub reason: Reason,
    pub file: Option<String>,
    // import しているモジュールの表示の名前。main.py なら None
    pub from: Option<String>,
}

// 標準ライブラリ・ジャッジのパッケージ・自作のモジュールのどれでもない import
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Missing {
    pub name: String,
    pub from: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bundle {
    // 埋め込んだもの。埋め込むものがなければ None（main.py のまま）
    pub source: Option<String>,
    pub modules: Vec<Module>,
    pub skipped: Vec<Skipped>,
    pub missing: Vec<Missing>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    // main.py そのものに構文の誤りがある（展開しない。F15 の 8）
    MainError,
    Bundle(Bundle),
}

// 道具の答え
#[derive(Debug, Deserialize)]
struct Answer {
    status: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    line: u64,
    #[serde(default)]
    column: u64,
    #[serde(default)]
    message: String,
    source: Option<String>,
    #[serde(default)]
    modules: Vec<AnswerModule>,
    #[serde(default)]
    skipped: Vec<Skipped>,
    #[serde(default)]
    missing: Vec<Missing>,
}

#[derive(Debug, Deserialize)]
struct AnswerModule {
    name: String,
    file: String,
    path: Option<PathBuf>,
}

impl Answer {
    // 「libraries/python/mylib.py:3:5: SyntaxError: …」の形（行が分からなければ、行と列を省く）
    fn place(&self) -> String {
        let at = if self.line > 0 {
            format!("{}:{}:{}", self.file, self.line, self.column)
        } else {
            self.file.clone()
        };
        format!("{at}: {}: {}", self.kind, self.message)
    }
}

// 処理系と、探す場所。dir は main.py のフォルダ、library は libraries/python（なければ None）
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    pub interpreter: &'a Path,
    pub kind: Interpreter,
    pub dir: &'a Path,
    pub library: Option<&'a Path>,
}

// main.py の中身 source から import をたどり、自作のモジュールを埋め込む。
// 道具が落ちた・終わらない・答えが読めないときと、モジュールに誤りがあるときは Err（送らない・コピーもしない。F15 の 8・足す条件 b）
pub fn bundle(places: Places, source: &str) -> Result<Found, String> {
    bundle_with(places, source, TOOL, TOOL_LIMIT)
}

fn bundle_with(places: Places, source: &str, tool: &str, limit: Duration) -> Result<Found, String> {
    let request = json!({
        "mode": "bundle",
        "source": source,
        "file": SOURCE,
        "dir": text_path(places.dir)?,
        "library": places.library.map(text_path).transpose()?,
        "library_name": LIBRARY_DIR,
        "judge": places.kind.judge_packages(),
        "limit": MODULE_LIMIT,
        "begin": BEGIN,
        "end": END,
        "separator": "、",
    });
    let answer = run_tool(places, &request, tool, limit)
        .map_err(|reason| format!("自作のモジュールを展開できませんでした：{reason}"))?;
    match answer.status.as_str() {
        "ok" => {}
        "main_error" => return Ok(Found::MainError),
        "module_error" => {
            return Err(format!(
                "自作のモジュールに誤りがあるので、展開できませんでした\n{}",
                answer.place()
            ));
        }
        "unreadable" => {
            return Err(format!(
                "自作のモジュール「{}」を読めないので、展開できませんでした（{}）",
                answer.file, answer.message
            ));
        }
        "too_large" => {
            return Err(format!(
                "自作のモジュール「{}」は 512 KiB を超えているので、展開できませんでした",
                answer.file
            ));
        }
        "encoding" => {
            return Err(format!(
                "{SOURCE} の文字コードの宣言（{}）が UTF-8 ではないので、自作のモジュールを展開できませんでした",
                answer.message
            ));
        }
        other => {
            return Err(format!(
                "自作のモジュールを展開できませんでした：道具の答えが読めません（{other}）"
            ));
        }
    }
    let roots: Vec<PathBuf> = std::iter::once(places.dir)
        .chain(places.library)
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    let mut modules = Vec::new();
    for module in answer.modules {
        let modified_ms = match &module.path {
            Some(path) => {
                // 道具も見ているが、もう一度、リンクを解いた本当の場所で見る
                let inside = path
                    .canonicalize()
                    .is_ok_and(|real| roots.iter().any(|root| real.starts_with(root)));
                if !inside {
                    return Err(format!(
                        "自作のモジュール「{}」の本当の場所が、{SOURCE} のフォルダと {LIBRARY_DIR} の外なので、展開できませんでした",
                        module.file
                    ));
                }
                crate::cpp_bundle::modified_ms(path)
            }
            None => None,
        };
        modules.push(Module {
            name: module.name,
            file: module.file,
            modified_ms,
        });
    }
    Ok(Found::Bundle(Bundle {
        source: answer.source,
        modules,
        skipped: answer.skipped,
        missing: answer.missing,
    }))
}

// 埋め込んだもの source を、処理系の compile() で確かめる（動かさない。送る前だけ。D-252）。通らなければ、送らなかった理由
pub fn check(places: Places, source: &str) -> Result<(), String> {
    check_with(places, source, TOOL, TOOL_LIMIT)
}

fn check_with(places: Places, source: &str, tool: &str, limit: Duration) -> Result<(), String> {
    let request = json!({ "mode": "check", "source": source, "file": SOURCE });
    let answer = run_tool(places, &request, tool, limit).map_err(|reason| {
        format!("モジュールを展開したものの構文を確かめられないので、提出しません：{reason}")
    })?;
    match answer.status.as_str() {
        "ok" => Ok(()),
        "error" => Err(format!(
            "モジュールを展開したものに構文の誤りがあるので、提出しません（行番号は展開したあとのものです）\n{}",
            answer.place()
        )),
        other => Err(format!(
            "モジュールを展開したものの構文を確かめられないので、提出しません：道具の答えが読めません（{other}）"
        )),
    }
}

// 道具に渡すパス（Windows では `\\?\` を外す）
fn text_path(path: &Path) -> Result<String, String> {
    #[cfg(windows)]
    let path = &crate::trust::without_verbatim(path);
    path.to_str().map(str::to_string).ok_or_else(|| {
        "自作のモジュールを展開できませんでした：フォルダの名前を読めません".to_string()
    })
}

// 道具を動かして、答えを読む。-I で、今のフォルダ・利用者の site-packages・PYTHON… の環境変数を読ませない。
// Err は理由だけ（絶対パスは隠す）
fn run_tool(
    places: Places,
    request: &Value,
    tool: &str,
    limit: Duration,
) -> Result<Answer, String> {
    let mut command = crate::process::command(places.interpreter);
    #[cfg(windows)]
    command.args(crate::python::UTF8_MODE);
    command
        .current_dir(places.dir)
        .args(["-I", "-B", "-c", tool]);
    crate::toolchain::clear_ide_env(&mut command);
    let input = crate::random::pipe_input(request.to_string().as_bytes())?;
    let result = crate::process::run(
        command,
        Some(input),
        &Limits {
            time: Some(limit),
            output: OUTPUT_LIMIT,
            memory: None,
        },
        &Arc::new(AtomicBool::new(false)),
        |_, _| {},
    )
    .map_err(|error| format!("処理系を{error}"))?;
    match result.outcome {
        Outcome::Exited(0) => {
            serde_json::from_slice(&result.stdout).map_err(|_| "道具の答えが読めません".to_string())
        }
        Outcome::TimedOut => Err(format!("{} 秒で終わりません", limit.as_secs())),
        Outcome::Exited(code) => {
            let stderr = String::from_utf8_lossy(&result.stderr);
            let last = stderr.lines().rfind(|line| !line.trim().is_empty());
            let mut hidden = vec![(places.dir, "."), (places.interpreter, "<処理系>")];
            hidden.extend(places.library.map(|library| (library, LIBRARY_DIR)));
            Err(format!(
                "道具が終了コード {code} で終わりました（{}）",
                crate::rust_check::mask_paths(last.unwrap_or("標準エラーなし").trim(), &hidden)
            ))
        }
        other => Err(format!("道具が異常に終わりました（{other:?}）")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // 捨てるときに消す一時フォルダ（main.py の main/ と、libraries/python の app/libraries/python/。日本語と空白のある名前）
    struct Temp {
        root: PathBuf,
        main: PathBuf,
        library: PathBuf,
    }

    impl Temp {
        fn new(name: &str) -> Temp {
            Temp::named(name, "展開 の試し")
        }

        // PyPy は PYTHONPATH に ASCII でない文字があると動かないので、実行と比べるテストは ASCII の名前にする
        fn named(name: &str, folder: &str) -> Temp {
            let root = std::env::temp_dir().join(format!(
                "atcoder-studio-python-bundle-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            let main = root.join(folder).join("main");
            let library = root.join(folder).join("app").join(LIBRARY_DIR);
            fs::create_dir_all(&main).unwrap();
            fs::create_dir_all(&library).unwrap();
            Temp {
                root,
                main: main.canonicalize().unwrap(),
                library: library.canonicalize().unwrap(),
            }
        }

        fn beside(&self, name: &str, text: impl AsRef<[u8]>) -> &Temp {
            write(&self.main.join(name), text.as_ref());
            self
        }

        fn library(&self, name: &str, text: impl AsRef<[u8]>) -> &Temp {
            write(&self.library.join(name), text.as_ref());
            self
        }

        fn places<'a>(&'a self, interpreter: &'a (Interpreter, PathBuf)) -> Places<'a> {
            Places {
                interpreter: &interpreter.1,
                kind: interpreter.0,
                dir: &self.main,
                library: Some(&self.library),
            }
        }

        fn bundle(&self, interpreter: &(Interpreter, PathBuf), source: &str) -> Bundle {
            match bundle(self.places(interpreter), source).unwrap() {
                Found::Bundle(bundle) => bundle,
                Found::MainError => panic!(
                    "{} で main.py に構文の誤り：{source:?}",
                    interpreter.0.label()
                ),
            }
        }

        // 埋め込んだものだけを、別の空のフォルダに Main.py として置いて動かす（ジャッジと同じ形）
        fn run_alone(&self, interpreter: &(Interpreter, PathBuf), source: &str) -> String {
            let alone = self.root.join("alone");
            let _ = fs::remove_dir_all(&alone);
            write(&alone.join("Main.py"), source.as_bytes());
            run(&interpreter.1, &alone, "Main.py", None)
        }

        // main.py を、libraries/python を PYTHONPATH にして動かす（手元の実行）
        fn run_here(&self, interpreter: &(Interpreter, PathBuf), source: &str) -> String {
            self.beside("main.py", source);
            run(&interpreter.1, &self.main, "main.py", Some(&self.library))
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    // 標準出力（改行は LF にする）。失敗したら、標準エラーの最後の行
    fn run(interpreter: &Path, dir: &Path, script: &str, library: Option<&Path>) -> String {
        let mut command = crate::process::command(interpreter);
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_uppercase().starts_with("PYTHON") {
                command.env_remove(name);
            }
        }
        if let Some(library) = library {
            command.env("PYTHONPATH", text_path(library).unwrap());
        }
        let output = command
            .args(["-X", "utf8", "-B", script])
            .current_dir(dir)
            .output()
            .unwrap();
        if output.status.success() {
            String::from_utf8(output.stdout).unwrap().replace('\r', "")
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            format!("失敗：{}", stderr.lines().last().unwrap_or_default())
        }
    }

    // 手元にある処理系の全部で試す（なければ飛ばしたと出す）
    fn interpreters() -> Vec<(Interpreter, PathBuf)> {
        crate::python::interpreters_for_test()
    }

    fn names(bundle: &Bundle) -> Vec<String> {
        bundle.modules.iter().map(Module::label).collect()
    }

    // 文に、一時フォルダの絶対パス（`\\?\`・`/`・`\` の形）がないこと（f）
    fn assert_no_absolute_path(temp: &Temp, text: &str) {
        let marker = temp.root.file_name().unwrap().to_str().unwrap();
        assert!(!text.contains(marker), "一時フォルダの名前がある：{text}");
        assert!(!text.contains(r"\\?\"), "{text}");
    }

    // 道具の文は ASCII だけ（-c で渡す。足す条件 e）で、命令の長さの上限より十分短い
    #[test]
    fn keeps_the_tool_short_and_ascii() {
        assert!(TOOL.is_ascii());
        assert!(TOOL.len() < 16_000, "{} 字", TOOL.len());
        assert!(!TOOL.contains('\r'));
    }

    #[test]
    fn finds_and_makes_the_library_dir() {
        let temp = Temp::new("dir");
        let app = temp.root.join("new-app");
        assert_eq!(library_dir(&app), None);
        let dir = ensure_library_dir(&app).unwrap();
        assert!(dir.is_dir());
        assert_eq!(library_dir(&app), Some(dir.clone()));
        assert_eq!(ensure_library_dir(&app), Ok(dir));
    }

    // AC30-02・AC30-04・AC30-05：パッケージ・中のモジュール・相対 import・入れ子・`from x import *` の __all__
    #[test]
    fn embeds_modules_and_packages() {
        let temp = Temp::named("packages", "ascii");
        temp.library("acd_one.py", "def f(x):\n    return x + 1\n")
            .library(
                "acd_pkg/__init__.py",
                "from .seg import Seg\nfrom . import deep\n__all__ = ['extra']\n",
            )
            .library(
                "acd_pkg/seg.py",
                "from acd_one import f\nclass Seg:\n    '''木 \\\\ '''\n    def v(self):\n        return f(10)\n",
            )
            .library("acd_pkg/deep/__init__.py", "from .inner import x\nfrom ..seg import Seg as S\n")
            .library("acd_pkg/deep/inner.py", "x = 7\n")
            .library("acd_pkg/extra.py", "y = 5\n")
            .library("acd_pkg/unused.py", "raise SystemExit('使わないもの')\n")
            .beside("acd_util.py", "import acd_one\nname = '隣'\n");
        let source = "import sys\nfrom acd_pkg import Seg\nfrom acd_pkg import *\nimport acd_pkg.deep\ndef main():\n    import acd_util\n    print(Seg().v(), acd_pkg.deep.x, extra.y, acd_util.name, acd_util.acd_one.f(1))\n    print(acd_util.__file__, acd_pkg.deep.__name__, acd_pkg.deep.S is Seg)\nmain()\n";
        for interpreter in interpreters() {
            let bundle = temp.bundle(&interpreter, source);
            let mut files = names(&bundle);
            files.sort();
            assert_eq!(
                files,
                [
                    "acd_one（libraries/python/acd_one.py）",
                    "acd_pkg.deep.inner（libraries/python/acd_pkg/deep/inner.py）",
                    "acd_pkg.deep（libraries/python/acd_pkg/deep/__init__.py）",
                    "acd_pkg.extra（libraries/python/acd_pkg/extra.py）",
                    "acd_pkg.seg（libraries/python/acd_pkg/seg.py）",
                    "acd_pkg（libraries/python/acd_pkg/__init__.py）",
                    "acd_util（acd_util.py）",
                ]
            );
            assert!(bundle.modules.iter().all(|m| m.modified_ms.is_some()));
            assert_eq!((bundle.skipped.len(), bundle.missing.len()), (0, 0));
            let embedded = bundle.source.unwrap();
            assert!(embedded.contains("# ---- 展開：自作のモジュール（"));
            assert!(embedded.contains("# ---- 展開ここまで ----\n"));
            assert_no_absolute_path(&temp, &embedded);
            assert_eq!(
                temp.run_alone(&interpreter, &embedded),
                "11 7 5 隣 2\n<acd_util> acd_pkg.deep True\n"
            );
            // 手元の実行と同じ（__file__ の行だけ違う）
            let here = temp.run_here(&interpreter, source);
            assert_eq!(here.lines().next(), Some("11 7 5 隣 2"));
            check(temp.places(&interpreter), &embedded).unwrap();
        }
    }

    // AC30-10：自作のモジュールを使わなければ、何も変えない
    #[test]
    fn leaves_a_main_without_own_modules() {
        let temp = Temp::new("none");
        temp.library("acd_one.py", "raise SystemExit('動かさない')\n");
        for interpreter in interpreters() {
            let bundle = temp.bundle(
                &interpreter,
                "import sys, heapq\nimport numpy as np\nprint(1)\n",
            );
            assert_eq!(bundle, Bundle::default());
        }
    }

    // 利用者のコードを動かさない（d）：動かすとファイルを作って終わるモジュールを埋め込んでも、何も起きない
    #[test]
    fn never_runs_the_users_code() {
        let temp = Temp::new("run");
        let code = "open('ran.txt', 'w').close()\nraise SystemExit(3)\n";
        temp.library("acd_pkg/__init__.py", code)
            .library("acd_pkg/sub.py", code)
            .beside("acd_side.py", code)
            // 道具が使う標準ライブラリと同じ名前のもの
            .beside("ast.py", code)
            .beside("json.py", code)
            .library("tokenize.py", code);
        for interpreter in interpreters() {
            let source = "import acd_side, acd_pkg.sub\nopen('ran.txt', 'w')\n";
            assert_eq!(temp.bundle(&interpreter, source).modules.len(), 3);
        }
        assert!(!temp.main.join("ran.txt").exists());
        assert!(!temp.main.join("__pycache__").exists());
        assert!(!temp.library.join("__pycache__").exists());
    }

    // AC30-06：main.py の隣が libraries/python より先。実行と埋め込みで同じ
    #[test]
    fn prefers_the_module_beside_main() {
        let temp = Temp::named("beside", "ascii");
        temp.library("acd_both.py", "where = 'library'\n")
            .beside("acd_both.py", "where = 'beside'\n");
        let source = "import acd_both\nprint(acd_both.where)\n";
        for interpreter in interpreters() {
            let bundle = temp.bundle(&interpreter, source);
            assert_eq!(names(&bundle), ["acd_both（acd_both.py）"]);
            assert_eq!(
                temp.run_alone(&interpreter, &bundle.source.unwrap()),
                "beside\n"
            );
            assert_eq!(temp.run_here(&interpreter, source), "beside\n");
        }
    }

    // 足す条件 d：`__init__.py` のないフォルダが隣にあるとき、実行で読まれるものと同じものを埋め込む
    #[test]
    fn treats_folders_without_init_like_a_real_run() {
        let temp = Temp::named("namespace", "ascii");
        temp.beside("acd_ns_a/where.py", "x = 'beside'\n")
            .library("acd_ns_a.py", "x = 'library の .py'\n")
            .beside("acd_ns_b/where.py", "x = 'beside'\n")
            .library("acd_ns_b/__init__.py", "x = 'library のパッケージ'\n")
            .beside("acd_ns_c/one.py", "x = 'beside'\n")
            .library("acd_ns_c/two.py", "x = 'library'\n")
            .library("acd_ns_c/deep/three.py", "from ..two import x\n")
            // 標準ライブラリのパッケージと同じ名前のフォルダ（中身のあるパッケージが勝つ）
            .beside("json/data.txt", "");
        let source = "import acd_ns_a, acd_ns_b, acd_ns_c.one, acd_ns_c.two, json\nfrom acd_ns_c.deep import three\nprint(acd_ns_a.x, acd_ns_b.x, acd_ns_c.one.x, acd_ns_c.two.x, three.x, json.dumps(1))\n";
        let expected = "library の .py library のパッケージ beside library library 1\n";
        for interpreter in interpreters() {
            let bundle = temp.bundle(&interpreter, source);
            assert_eq!(bundle.skipped, []);
            assert!(
                names(&bundle).contains(&"acd_ns_c（acd_ns_c/）".to_string()),
                "{:?}",
                names(&bundle)
            );
            assert_eq!(
                temp.run_alone(&interpreter, &bundle.source.unwrap()),
                expected
            );
            assert_eq!(temp.run_here(&interpreter, source), expected);
        }
    }

    // AC30-07・AC30-12・F15 の 5：入れないものと、その理由
    #[test]
    fn reports_what_is_not_embedded() {
        let temp = Temp::new("skipped");
        temp.library("heapq.py", "fake = 1\n")
            .library("atcoder/__init__.py", "")
            .library("atcoder/dsu.py", "")
            .library("acd_bin.pyc", "x")
            .library(
                "acd_one.py",
                "import acd_missing_package\nimport acd_two.nothing\n",
            )
            .library("acd_two/__init__.py", "from .. import above\n");
        let source = "from . import sibling\nimport heapq, atcoder.dsu, acd_bin, acd_one, acd_other_missing\nimport sys, math\n";
        for interpreter in interpreters() {
            let bundle = temp.bundle(&interpreter, source);
            let skipped: Vec<(&str, Reason, Option<&str>, Option<&str>)> = bundle
                .skipped
                .iter()
                .map(|s| {
                    (
                        s.name.as_str(),
                        s.reason,
                        s.file.as_deref(),
                        s.from.as_deref(),
                    )
                })
                .collect();
            let one = Some("libraries/python/acd_one.py");
            assert_eq!(
                skipped,
                [
                    (".", Reason::Relative, None, None),
                    (
                        "heapq",
                        Reason::Standard,
                        Some("libraries/python/heapq.py"),
                        None
                    ),
                    (
                        "atcoder",
                        Reason::Judge,
                        Some("libraries/python/atcoder/__init__.py"),
                        None
                    ),
                    (
                        "acd_bin",
                        Reason::Binary,
                        Some("libraries/python/acd_bin.pyc"),
                        None
                    ),
                    ("acd_two.nothing", Reason::Missing, None, one),
                ]
            );
            let missing: Vec<(&str, Option<&str>)> = bundle
                .missing
                .iter()
                .map(|m| (m.name.as_str(), m.from.as_deref()))
                .collect();
            assert_eq!(
                missing,
                [("acd_other_missing", None), ("acd_missing_package", one)]
            );
            assert_eq!(
                names(&bundle),
                [
                    "acd_one（libraries/python/acd_one.py）",
                    "acd_two（libraries/python/acd_two/__init__.py）"
                ]
            );
        }
    }

    // AC30-11：docstring と `from __future__` の後ろに入る。1 行に続けて書いたもの・頭のコメント・BOM・CRLF でも動く
    #[test]
    fn inserts_after_the_docstring_and_future_imports() {
        let temp = Temp::new("position");
        // モジュールには main.py の `from __future__` が移らない（注釈が文字にならない）
        temp.library(
            "acd_ann.py",
            "def g(a: int):\n    return a\nkind = type(g.__annotations__['a']).__name__\n",
        );
        let tail = "def h(a: Undefined):\n    return a\nprint(__doc__, acd_ann.kind)\n";
        let plain = tail.replace(": Undefined", "");
        let cases = [
            (
                format!(
                    "'''説明\n2 行目'''\nfrom __future__ import annotations\nimport acd_ann\n{tail}"
                ),
                "説明\n2 行目 type\n",
            ),
            (
                format!(
                    "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n# 題\n\n'説明'  # 後ろ\n\n# import の前\nfrom __future__ import (annotations,\n    division)  # 後ろ\nimport acd_ann\n{tail}"
                ),
                "説明 type\n",
            ),
            (
                format!("'説明'; from __future__ import annotations; import acd_ann\n{tail}"),
                "説明 type\n",
            ),
            (
                format!("from __future__ import annotations; import acd_ann\n{tail}"),
                "None type\n",
            ),
            (format!("'説明'; import acd_ann\n{plain}"), "説明 type\n"),
            (
                format!("'説明'; # 続かない\nimport acd_ann\n{plain}"),
                "説明 type\n",
            ),
            (
                format!("'説明'; \\\nimport acd_ann\n{plain}"),
                "説明 type\n",
            ),
            (
                format!("('説明'\n)\nimport acd_ann\n{plain}"),
                "説明 type\n",
            ),
            (
                format!("# coding: utf-8\nimport acd_ann\n{plain}"),
                "None type\n",
            ),
            (
                format!("@(lambda f: f)\ndef k():\n    import acd_ann\nimport acd_ann\n{plain}"),
                "None type\n",
            ),
            ("import acd_ann; print(acd_ann.kind)".to_string(), "type\n"),
        ];
        for interpreter in interpreters() {
            for (source, expected) in &cases {
                // PyPy は、docstring と同じ行の `from __future__` を構文の誤りにする（埋め込む前から動かない）
                if interpreter.0 == Interpreter::Pypy && source.starts_with("'説明'; from") {
                    assert_eq!(
                        bundle(temp.places(&interpreter), source),
                        Ok(Found::MainError)
                    );
                    continue;
                }
                for form in [
                    source.clone(),
                    source.replace('\n', "\r\n"),
                    format!("\u{feff}{source}"),
                ] {
                    let embedded = temp.bundle(&interpreter, &form).source.unwrap();
                    assert_eq!(
                        temp.run_alone(&interpreter, &embedded),
                        *expected,
                        "{embedded}"
                    );
                    assert_eq!(
                        embedded.starts_with('\u{feff}'),
                        form.starts_with('\u{feff}')
                    );
                    // 足した行の改行は main.py にそろえる
                    let lone = embedded.replace("\r\n", "").contains('\n');
                    assert_eq!(lone, !form.contains("\r\n"), "{embedded:?}");
                    // 利用者が書いた所は変えない
                    if let Some(rest) = form.split_once("def h(") {
                        assert!(embedded.ends_with(&format!("def h({}", rest.1)));
                    }
                }
            }
        }
    }

    // 足す条件 c：どんな中身でも、埋め込んだものから元のソースに戻る（道具が毎回確かめ、だめなら 1 行の形にする）
    #[test]
    fn keeps_the_module_text_exactly() {
        let temp = Temp::new("text");
        let modules: [(&str, &str, &str); 11] = [
            ("acd_t0", "x = '''三重'''\n", "三重"),
            ("acd_t1", "x = \"\"\"三重\"\"\"\n", "三重"),
            ("acd_t2", "x = '''a''' + \"\"\"b\"\"\"\n", "ab"),
            ("acd_t3", "x = '\\\\n' + r'\\d'\n", "\\n\\d"),
            ("acd_t4", "x = 'a' + \\\n    'b'\n", "ab"),
            ("acd_t5", "x = 1\rx = 'CR'\r", "CR"),
            ("acd_t6", "x = '改行なし'", "改行なし"),
            ("acd_t7", "x = '終わりが \\\\'  # \\", "終わりが \\"),
            ("acd_t8", "x = \"引用符で終わる\"", "引用符で終わる"),
            ("acd_t9", "x = '''1\r\n2'''\r\n", "1\n2"),
            (
                "acd_t10",
                "x = 'a\u{2028}b\u{c}c\\x00'.replace('\\x00', '')\n",
                "a\u{2028}b\u{c}c",
            ),
        ];
        for (name, text, _) in &modules {
            temp.library(&format!("{name}.py"), text);
        }
        temp.library("acd_empty.py", "");
        for interpreter in interpreters() {
            for newline in ["\n", "\r\n"] {
                let mut source = format!("import acd_empty{newline}");
                for (name, _, _) in &modules {
                    source.push_str(&format!(
                        "import {name}{newline}print(ascii({name}.x)){newline}"
                    ));
                }
                let embedded = temp.bundle(&interpreter, &source).source.unwrap();
                // 読みやすい形と、1 行の形の両方が使われている
                assert!(
                    embedded.contains(&format!("(False, r'''x = \"\"\"三重\"\"\"{newline}'''),"))
                );
                assert!(
                    embedded.contains("'acd_t2': (False, '")
                        || embedded.contains("'acd_t2': (False, \"")
                );
                let output = temp.run_alone(&interpreter, &embedded);
                let expected: Vec<String> = modules
                    .iter()
                    .map(|(_, _, value)| {
                        let escaped: String = value
                            .chars()
                            .map(|c| match c {
                                '\\' => "\\\\".to_string(),
                                '\n' => "\\n".to_string(),
                                ' '..='~' => c.to_string(),
                                c if (c as u32) < 0x100 => format!("\\x{:02x}", c as u32),
                                c => format!("\\u{:04x}", c as u32),
                            })
                            .collect();
                        format!("'{escaped}'")
                    })
                    .collect();
                assert_eq!(output.lines().collect::<Vec<_>>(), expected);
            }
        }
    }

    // e：BOM・CRLF・cp932 の宣言のあるモジュールは、文字にして埋め込む。宣言のない cp932 は、名前を出して止める
    #[test]
    fn reads_modules_in_other_encodings() {
        let temp = Temp::new("encoding");
        // 「あ」の cp932 は 82 A0
        temp.library("acd_bom.py", "\u{feff}x = 'い'\r\n")
            .library(
                "acd_932.py",
                b"# -*- coding: cp932 -*-\r\nx = '\x82\xa0'\r\n",
            )
            .library("acd_bad.py", b"x = '\x82\xa0'\n");
        for interpreter in interpreters() {
            let source = "import acd_bom, acd_932\nprint(acd_932.x + acd_bom.x)\n";
            let embedded = temp.bundle(&interpreter, source).source.unwrap();
            assert_eq!(temp.run_alone(&interpreter, &embedded), "あい\n");
            let error = bundle(temp.places(&interpreter), "import acd_bad\n").unwrap_err();
            assert!(error.contains("libraries/python/acd_bad.py"), "{error}");
            assert_no_absolute_path(&temp, &error);
            // UTF-8 でない宣言のある main.py には埋め込まない（F15 の 10）。埋め込むものがなければ今までどおり
            let error = bundle(
                temp.places(&interpreter),
                "# coding: cp932\nimport acd_bom\n",
            )
            .unwrap_err();
            assert!(error.contains("cp932"), "{error}");
            let untouched = temp.bundle(&interpreter, "# coding: cp932\nimport sys\n");
            assert_eq!(untouched, Bundle::default());
        }
    }

    // AC30-08：モジュールの構文の誤りは、ファイルと行を出して止める。main.py そのものの誤りとは分ける（F15 の 8・足す条件 b）
    #[test]
    fn stops_at_errors_in_modules_but_not_in_main() {
        let temp = Temp::new("syntax");
        temp.library("acd_syntax.py", "x = 1\nif True\n    pass\n")
            .library("acd_return.py", "import acd_one\nreturn 1\n")
            .library("acd_large.py", "#".repeat(MODULE_LIMIT + 1));
        for interpreter in interpreters() {
            let places = temp.places(&interpreter);
            for (name, at) in [("acd_syntax", "2:"), ("acd_return", "2:")] {
                let error = bundle(places, &format!("import {name}\n")).unwrap_err();
                assert!(
                    error.contains(&format!("libraries/python/{name}.py:{at}")),
                    "{error}"
                );
                assert!(error.contains("SyntaxError"), "{error}");
                assert_no_absolute_path(&temp, &error);
            }
            let error = bundle(places, "import acd_large\n").unwrap_err();
            assert!(
                error.contains("acd_large.py") && error.contains("512 KiB"),
                "{error}"
            );
            for source in ["import acd_syntax\nif True\n", "return 1\n", "x = '\0'\n"] {
                assert_eq!(bundle(places, source), Ok(Found::MainError), "{source:?}");
            }
        }
    }

    // 足す条件 b：道具が落ちた・終わらない・答えが読めないときは、main.py の誤りと違って Err（送らない）
    #[test]
    fn refuses_when_the_tool_itself_fails() {
        let temp = Temp::new("tool");
        for interpreter in interpreters() {
            let places = temp.places(&interpreter);
            let long = Duration::from_secs(60);
            let crash = "import os\nraise RuntimeError(os.getcwd())";
            for (tool, limit, expected) in [
                (crash, long, "RuntimeError"),
                ("print('{}')", long, "答えが読めません"),
                ("print('not json')", long, "答えが読めません"),
                ("print('{\"status\": \"other\"}')", long, "答えが読めません"),
                (
                    "import time\ntime.sleep(60)",
                    Duration::from_secs(1),
                    "1 秒で終わりません",
                ),
            ] {
                for error in [
                    bundle_with(places, "import sys\n", tool, limit).unwrap_err(),
                    check_with(places, "import sys\n", tool, limit).unwrap_err(),
                ] {
                    assert!(error.contains(expected), "{error}");
                    assert_no_absolute_path(&temp, &error);
                }
            }
        }
        let nowhere = (Interpreter::Cpython, temp.root.join("no-python"));
        let error = bundle(temp.places(&nowhere), "import sys\n").unwrap_err();
        assert!(error.contains("起動できません"), "{error}");
        assert_no_absolute_path(&temp, &error);
    }

    // 送る前の確かめ：compile() だけで、動かさない
    #[test]
    fn checks_the_embedded_source_without_running_it() {
        let temp = Temp::new("check");
        for interpreter in interpreters() {
            let places = temp.places(&interpreter);
            check(places, "open('ran.txt', 'w')\n").unwrap();
            assert!(!temp.main.join("ran.txt").exists());
            let error = check(places, "x = 1\nreturn x\n").unwrap_err();
            assert!(error.contains("main.py:2:"), "{error}");
            assert_no_absolute_path(&temp, &error);
        }
    }

    // d：リンク（Windows はジャンクション）の先が 2 つのフォルダの外のものは入れない。2 つの中を指すものは入れる
    #[test]
    fn does_not_follow_links_to_the_outside() {
        let temp = Temp::new("links");
        let outside = temp.root.join("outside");
        write(&outside.join("acd_secret.py"), b"x = 'outside'\n");
        write(&outside.join("__init__.py"), b"x = 'outside'\n");
        temp.library("acd_real/__init__.py", "x = 'inside'\n");
        #[cfg(windows)]
        let _links = [
            crate::win::TestJunction::new(&temp.library.join("acd_out"), &outside),
            crate::win::TestJunction::new(
                &temp.main.join("acd_in"),
                &temp.library.join("acd_real"),
            ),
        ];
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, temp.library.join("acd_out")).unwrap();
            std::os::unix::fs::symlink(temp.library.join("acd_real"), temp.main.join("acd_in"))
                .unwrap();
        }
        for interpreter in interpreters() {
            let inside = temp.bundle(&interpreter, "import acd_in\nprint(acd_in.x)\n");
            assert_eq!(names(&inside), ["acd_in（acd_in/__init__.py）"]);
            match bundle(temp.places(&interpreter), "import acd_out.acd_secret\n") {
                Ok(Found::Bundle(bundle)) => {
                    assert_eq!(bundle.source, None);
                    assert_eq!(bundle.skipped[0].reason, Reason::Outside);
                    assert_eq!(
                        bundle.skipped[0].file.as_deref(),
                        Some("libraries/python/acd_out/__init__.py")
                    );
                }
                // 処理系がリンクを解けないときは、Rust の側で止まる（外のものは入らない）
                Err(error) => {
                    assert!(error.contains("の外なので"), "{error}");
                    assert_no_absolute_path(&temp, &error);
                }
                other => panic!("{other:?}"),
            }
        }
    }
}
