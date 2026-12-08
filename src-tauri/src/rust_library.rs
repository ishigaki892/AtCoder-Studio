// Rust の自作のライブラリのクレートの展開（Phase 29 作業 1。D-249・D-251。Windows 版で新しく書いた。元の版のコードは写していない）
//
// - アプリのフォルダの libraries/rust/ の中のクレートを、問題の Cargo.toml のパスの依存で使う。提出と「コードをコピー」のとき、
//   main から使っているものを、main（Phase 28 で `mod x;` を展開したもの）の後ろに `mod <名前> { … }` として入れる（F13 の 14）
// - 書き換え（文字列・文字・コメントの中は変えない。rust_bundle.rs の字句を使う。F13 の 10）
//   - ライブラリの中の `crate::`（`$crate::` も）を `crate::<名前>::` に
//   - ライブラリの中の `#[macro_export]` は属性を外し、定義のあとに `pub(crate) use m;`。サブモジュールのものは、ライブラリの根にも出す（F13 の 11）
//   - main とライブラリの中の、パスの頭の `<名前>::`・`::<名前>::`・`use <名前>` を `crate::<名前>` に。`extern crate <名前>;` は消す
// - ライブラリかどうかは、依存のフォルダを canonicalize した先が libraries/rust の中かで決める（リンク・ジャンクションの先が外なら外。F13 の 13）
// - コードで使う名前は、rename があればそれ、なければ lib の対象の名前（パッケージの名前ではない。元の版の ac-library-rs の不具合の形を避ける）
// - proc-macro と build.rs のあるクレートは入れない（注意を出す。AC29-11）
// - 表示の名前・目印のコメントに、絶対パスを入れない（提出のコードは、コンテストのあと公開されるため）

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::cpp_bundle::{modified_ms, newline_of, relative_name};
use crate::rust_bundle::{Kind, Module, Unexpanded, after_matching, read_module, tokens};

// 自作のライブラリの置き場所（アプリのフォルダの中。Phase 29。D-249）
pub const LIBRARY_DIR: &str = "libraries/rust";

// アプリのフォルダに libraries/rust があれば、その場所
pub fn library_dir(app_dir: &Path) -> Option<PathBuf> {
    let dir = app_dir.join(LIBRARY_DIR);
    dir.is_dir().then_some(dir)
}

// 「ライブラリのフォルダを開く（Rust）」の前に、libraries/rust を作る（なければ。AC29-01）
pub fn ensure_library_dir(app_dir: &Path) -> Result<PathBuf, String> {
    let dir = app_dir.join(LIBRARY_DIR);
    std::fs::create_dir_all(&dir).map_err(|_| "ライブラリのフォルダを作れません".to_string())?;
    Ok(dir)
}

// 設定の画面の、問題の Cargo.toml に写して使う行（F13 の 15・16）。パスは `/` 区切りで `\\?\` を付けない
// （TOML のふつうの文字列の中の `\` はエスケープになるため）
pub fn dependency_template(app_dir: &Path) -> String {
    let path = format!(
        "{}/mylib",
        crate::rust_check::plain_path(&app_dir.join(LIBRARY_DIR))
    );
    format!("mylib = {{ path = {} }}", crate::rust_check::quoted(&path))
}

// `cargo metadata --no-deps` の依存（使うところだけ）
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Dependency {
    // パッケージの名前
    pub name: String,
    // crates.io なら `registry+…`、git なら `git+…`、パスなら null
    #[serde(default)]
    pub source: Option<String>,
    // 通常の依存は null、`dev`・`build`
    #[serde(default)]
    pub kind: Option<String>,
    // Cargo.toml のキー（名前を変えたとき）
    #[serde(default)]
    pub rename: Option<String>,
    // パスの依存のフォルダ
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub req: String,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default = "yes")]
    pub uses_default_features: bool,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub target: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub kind: Vec<String>,
    pub src_path: PathBuf,
}

// `cargo metadata --no-deps` のパッケージ（使うところだけ）
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub manifest_path: PathBuf,
    #[serde(default)]
    pub edition: String,
    pub targets: Vec<Target>,
    pub dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

// 入れなかった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryProblem {
    // proc-macro のクレート
    ProcMacro,
    // build.rs のあるクレート
    BuildScript,
    // lib の対象がない
    NoLibraryTarget,
}

// 入れたライブラリ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludedLibrary {
    // コードで使う名前（入れた `mod` の名前）
    pub name: String,
    // 表示の場所（例：libraries/rust/mylib）
    pub place: String,
    // 入れたファイル（lib.rs が先。名前はライブラリのフォルダからの相対のパス。例：src/lib.rs）
    pub files: Vec<Module>,
    // ライブラリのフォルダ（canonicalize 済み。送る前のビルドの確かめで、依存から除くのに使う。表示には使わない）
    pub dir: PathBuf,
}

// 使っているが入れなかったライブラリ（libraries/rust の中のもの）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcludedLibrary {
    pub name: String,
    pub place: String,
    pub problem: LibraryProblem,
}

// 入れたライブラリの依存（ジャッジにあるかの確かめと、送る前のビルドの確かめに使う）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryDependency {
    // どのライブラリの依存か（コードで使う名前）
    pub library: String,
    pub dependency: Dependency,
}

// 展開の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    // main（書き換えたもの）とライブラリ。入れるものがなければ、もとの中身のまま
    pub source: String,
    pub libraries: Vec<IncludedLibrary>,
    pub excluded: Vec<ExcludedLibrary>,
    // main の依存のうち、libraries/rust の中のもの（パッケージの名前。使っていなくても「ジャッジでは使えません」の注意を出さない）
    pub inside: Vec<String>,
    // 入れたライブラリの、crates.io・git・libraries/rust の外のパスの依存（通常の依存だけ）
    pub dependencies: Vec<LibraryDependency>,
    // 入れたライブラリの中の、展開できない `mod x;`（from は「ライブラリ mylib の src/lib.rs」の形）
    pub unexpanded: Vec<Unexpanded>,
    // 入れたライブラリの中の、include! などのあるファイル（「ライブラリ mylib の src/lib.rs」の形）
    pub includes: Vec<String>,
}

// metadata（`cargo metadata --no-deps` の出力）から、dir（パッケージのフォルダ）のパッケージを取り出す
pub fn package_in(metadata: &str, dir: &Path) -> Result<Package, String> {
    let metadata: Metadata = serde_json::from_str(metadata)
        .map_err(|_| "cargo metadata の出力を読めません".to_string())?;
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    metadata
        .packages
        .into_iter()
        .find(|package| {
            package
                .manifest_path
                .parent()
                .and_then(|parent| parent.canonicalize().ok())
                .is_some_and(|parent| parent == dir)
        })
        .ok_or_else(|| "Cargo パッケージが見つかりません".to_string())
}

// ---- 書き換え ----

// `::` の前にあっても、パスの区切りの前の名前とはみなさない語（`use ::x::y`・`= ::x::y` などの頭の `::`）
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "dyn", "else", "enum", "extern",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "static", "struct", "trait", "type", "unsafe", "use", "where", "while", "yield",
];

// `{` の種類
enum Brace {
    // `::{ … }`（use の組）。中の名前はパスの頭ではない
    Group,
    // インラインのモジュール（`mod a { … }`）
    Module(String),
    Other,
}

// text を書き換えたものと、パスの頭で使っていた名前（map の書いた名前）。own・map・newline は rewrite と同じ
fn analyze(
    text: &str,
    own: Option<&str>,
    map: &[(String, String)],
    newline: &str,
) -> (String, Vec<String>) {
    let tokens = tokens(text);
    let word = |k: usize| &text[tokens[k].start..tokens[k].end];
    let kind = |k: usize| tokens.get(k).map(|t| t.kind);
    let colon = |k: usize| kind(k) == Some(Kind::Punct(b':'));
    let ident_is = |k: usize, w: &str| kind(k) == Some(Kind::Ident) && word(k) == w;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut stack: Vec<Brace> = Vec::new();
    let mut root_exports: Vec<String> = Vec::new();
    for i in 0..tokens.len() {
        let token = tokens[i];
        match token.kind {
            Kind::Punct(b'{') => {
                let brace = if i >= 2 && colon(i - 1) && colon(i - 2) {
                    Brace::Group
                } else if i >= 2
                    && ident_is(i - 2, "mod")
                    && matches!(kind(i - 1), Some(Kind::Ident | Kind::RawIdent))
                {
                    Brace::Module(word(i - 1).to_string())
                } else {
                    Brace::Other
                };
                stack.push(brace);
            }
            Kind::Punct(b'}') => {
                stack.pop();
            }
            // ライブラリの中の `#[macro_export]`：属性を外し、定義のあとに `pub(crate) use m;`（F13 の 11）
            Kind::Punct(b'#')
                if own.is_some()
                    && kind(i + 1) == Some(Kind::Punct(b'['))
                    && ident_is(i + 2, "macro_export") =>
            {
                let end = after_matching(&tokens, i + 1, b'[', b']');
                let mut j = end;
                while kind(j) == Some(Kind::Punct(b'#')) && kind(j + 1) == Some(Kind::Punct(b'[')) {
                    j = after_matching(&tokens, j + 1, b'[', b']');
                }
                let modules: Option<Vec<&str>> = stack
                    .iter()
                    .map(|brace| match brace {
                        Brace::Module(name) => Some(name.as_str()),
                        _ => None,
                    })
                    .collect();
                let delimiter = match kind(j + 3) {
                    Some(Kind::Punct(b'{')) => Some((b'{', b'}')),
                    Some(Kind::Punct(b'(')) => Some((b'(', b')')),
                    Some(Kind::Punct(b'[')) => Some((b'[', b']')),
                    _ => None,
                };
                if let (Some(modules), Some((open, close))) = (modules, delimiter)
                    && ident_is(j, "macro_rules")
                    && kind(j + 1) == Some(Kind::Punct(b'!'))
                    && matches!(kind(j + 2), Some(Kind::Ident | Kind::RawIdent))
                {
                    let name = word(j + 2);
                    let body_end = after_matching(&tokens, j + 3, open, close);
                    let mut last = tokens[body_end - 1].end;
                    if open != b'{' && kind(body_end) == Some(Kind::Punct(b';')) {
                        last = tokens[body_end].end;
                    }
                    edits.push((token.start, tokens[end - 1].end, String::new()));
                    edits.push((last, last, format!("{newline}pub(crate) use {name};")));
                    if !modules.is_empty() {
                        root_exports.push(format!(
                            "pub(crate) use self::{}::{name};",
                            modules.join("::")
                        ));
                    }
                }
            }
            // ライブラリの中の `crate::`（`$crate::` も）を `crate::<own>::` に
            Kind::Ident if own.is_some() && word(i) == "crate" && colon(i + 1) && colon(i + 2) => {
                let at = tokens[i + 2].end;
                edits.push((at, at, format!("{}::", own.unwrap_or_default())));
            }
            Kind::Ident => {
                let Some((from, to)) = map.iter().find(|(from, _)| from == word(i)) else {
                    continue;
                };
                if matches!(stack.last(), Some(Brace::Group)) {
                    continue;
                }
                let after = colon(i + 1) && colon(i + 2);
                if i >= 2 && colon(i - 1) && colon(i - 2) {
                    // `::名前::`：前に名前・`>` があれば別のクレートのパスの中（`other::mylib::x`・`$crate::mylib`）
                    let qualified = i >= 3
                        && match tokens[i - 3].kind {
                            Kind::Ident => !KEYWORDS.contains(&word(i - 3)),
                            Kind::RawIdent | Kind::Punct(b'>') => true,
                            _ => false,
                        };
                    if !qualified && after {
                        edits.push((tokens[i - 2].start, token.end, format!("crate::{to}")));
                        used.push(from.clone());
                    }
                    continue;
                }
                if i >= 1 && kind(i - 1) == Some(Kind::Punct(b'.')) {
                    continue;
                }
                if after || (i >= 1 && ident_is(i - 1, "use")) {
                    edits.push((token.start, token.end, format!("crate::{to}")));
                    used.push(from.clone());
                } else if i >= 2 && ident_is(i - 1, "crate") && ident_is(i - 2, "extern") {
                    // `extern crate 名前;` は消す（入れたモジュールと名前がぶつかるため）
                    let mut j = i + 1;
                    while j < tokens.len() && tokens[j].kind != Kind::Punct(b';') {
                        j += 1;
                    }
                    let end = tokens.get(j).map_or(token.end, |t| t.end);
                    edits.push((tokens[i - 2].start, end, String::new()));
                    used.push(from.clone());
                }
            }
            _ => {}
        }
    }
    edits.sort_by_key(|(start, _, _)| *start);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end, replacement) in edits {
        if start < last {
            continue;
        }
        out.push_str(&text[last..start]);
        out.push_str(&replacement);
        last = end;
    }
    out.push_str(&text[last..]);
    if !root_exports.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(newline);
        }
        for export in root_exports {
            out.push_str(&export);
            out.push_str(newline);
        }
    }
    (out, used)
}

// text の中のパスの頭の名前を書き換える。map は（書いた名前、入れた名前）。own はライブラリの中を書き換えるときのそのライブラリの名前
// （`crate::` を `crate::<own>::` にし、`#[macro_export]` を `pub(crate) use` にする）。newline は足す行の改行
pub(crate) fn rewrite(
    text: &str,
    own: Option<&str>,
    map: &[(String, String)],
    newline: &str,
) -> String {
    analyze(text, own, map, newline).0
}

// ---- 見つけ方と組み立て ----

// `include!`・`include_str!`・`include_bytes!` がある（文字列・コメントの中は数えない）
fn has_include(text: &str) -> bool {
    let tokens = tokens(text);
    tokens.windows(2).any(|pair| {
        pair[0].kind == Kind::Ident
            && matches!(
                &text[pair[0].start..pair[0].end],
                "include" | "include_str" | "include_bytes"
            )
            && pair[1].kind == Kind::Punct(b'!')
    })
}

// コードで使う名前（`-` は `_`）
fn code_name(name: &str) -> String {
    name.replace('-', "_")
}

fn lib_target(package: &Package) -> Option<&Target> {
    package.targets.iter().find(|target| {
        target.kind.iter().any(|kind| {
            matches!(
                kind.as_str(),
                "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
            )
        })
    })
}

// 依存のフォルダ（相対なら Cargo.toml のフォルダから。canonicalize 済み）
fn dependency_dir(dependency: &Dependency, manifest_dir: Option<&Path>) -> Option<PathBuf> {
    let path = dependency.path.as_ref()?;
    let path = match manifest_dir {
        Some(base) if path.is_relative() => base.join(path),
        _ => path.clone(),
    };
    path.canonicalize().ok()
}

// libraries/rust の中のパスの依存
struct Candidate {
    // このコードで使う名前
    code: String,
    // パッケージの名前
    package: String,
    dir: PathBuf,
}

struct Finder<F> {
    libraries: Option<PathBuf>,
    read_package: F,
    packages: std::collections::HashMap<PathBuf, Package>,
}

impl<F: FnMut(&Path) -> Result<Package, String>> Finder<F> {
    fn package(&mut self, dir: &Path) -> Result<&Package, String> {
        if !self.packages.contains_key(dir) {
            let package = (self.read_package)(dir)?;
            self.packages.insert(dir.to_path_buf(), package);
        }
        Ok(&self.packages[dir])
    }

    // dependencies のうち、通常の依存で libraries/rust の中のパスの依存
    fn candidates(
        &mut self,
        dependencies: &[Dependency],
        manifest_dir: Option<&Path>,
    ) -> Result<Vec<Candidate>, String> {
        let Some(libraries) = self.libraries.clone() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for dependency in dependencies.iter().filter(|d| d.kind.is_none()) {
            let Some(dir) = dependency_dir(dependency, manifest_dir) else {
                continue;
            };
            if !dir.starts_with(&libraries) {
                continue;
            }
            let package = self.package(&dir)?;
            let code = match &dependency.rename {
                Some(rename) => code_name(rename),
                None => code_name(lib_target(package).map_or(&package.name, |t| &t.name)),
            };
            out.push(Candidate {
                code,
                package: dependency.name.clone(),
                dir,
            });
        }
        Ok(out)
    }

    fn place(&self, dir: &Path) -> String {
        let relative = self
            .libraries
            .as_deref()
            .and_then(|libraries| relative_name(dir, libraries))
            .unwrap_or_default();
        format!("libraries/rust/{relative}")
    }
}

// 入れる途中のライブラリ
struct Pending {
    name: String,
    dir: PathBuf,
    root_name: String,
    // `mod x;` を展開した中身（書き換える前）
    text: String,
    // （このライブラリで書いた名前、ライブラリのフォルダ、その依存）
    references: Vec<(String, PathBuf, Dependency)>,
    files: Vec<Module>,
}

// main（Phase 28 で展開したもの）の後ろに、使っているライブラリを入れる。main_deps は問題のパッケージの依存、
// libraries は libraries/rust のフォルダ（なければ None）、read_package はフォルダの `cargo metadata --no-deps` を読む
pub fn attach(
    main: &str,
    main_deps: &[Dependency],
    libraries: Option<&Path>,
    read_package: impl FnMut(&Path) -> Result<Package, String>,
) -> Result<Attached, String> {
    let newline = newline_of(main);
    let mut finder = Finder {
        libraries: libraries.and_then(|dir| dir.canonicalize().ok()),
        read_package,
        packages: std::collections::HashMap::new(),
    };
    let main_candidates = finder.candidates(main_deps, None)?;
    let inside: Vec<String> = main_candidates.iter().map(|c| c.package.clone()).collect();
    // 入れる名前（フォルダごと。main で使う名前が先）
    let mut assigned: Vec<(PathBuf, String)> = Vec::new();
    let mut queue: std::collections::VecDeque<PathBuf> = std::collections::VecDeque::new();
    let main_map: Vec<(String, String)> = main_candidates
        .iter()
        .map(|c| (c.code.clone(), c.code.clone()))
        .collect();
    let (_, used) = analyze(main, None, &main_map, newline);
    for candidate in &main_candidates {
        if used.contains(&candidate.code) && !assigned.iter().any(|(d, _)| *d == candidate.dir) {
            assigned.push((candidate.dir.clone(), candidate.code.clone()));
            queue.push_back(candidate.dir.clone());
        }
    }
    let mut pending: Vec<Pending> = Vec::new();
    let mut excluded = Vec::new();
    let mut dependencies = Vec::new();
    let mut unexpanded = Vec::new();
    let mut includes = Vec::new();
    while let Some(dir) = queue.pop_front() {
        let name = assigned
            .iter()
            .find(|(d, _)| *d == dir)
            .map(|(_, n)| n.clone())
            .unwrap_or_default();
        let package = finder.package(&dir)?.clone();
        let place = finder.place(&dir);
        let problem = match lib_target(&package) {
            None => Some(LibraryProblem::NoLibraryTarget),
            Some(target) if target.kind.iter().any(|k| k == "proc-macro") => {
                Some(LibraryProblem::ProcMacro)
            }
            Some(_)
                if package
                    .targets
                    .iter()
                    .any(|t| t.kind.iter().any(|k| k == "custom-build")) =>
            {
                Some(LibraryProblem::BuildScript)
            }
            Some(_) => None,
        };
        if let Some(problem) = problem {
            excluded.push(ExcludedLibrary {
                name,
                place,
                problem,
            });
            continue;
        }
        let Some(target) = lib_target(&package) else {
            continue;
        };
        let root = target
            .src_path
            .canonicalize()
            .unwrap_or(target.src_path.clone());
        let root_name = relative_name(&root, &dir).unwrap_or_else(|| "src/lib.rs".to_string());
        let content = read_module(&root)
            .ok_or_else(|| format!("ライブラリ「{name}」の {root_name} を読めません"))?;
        let bundle = crate::rust_bundle::bundle(&root, &content, &dir)
            .map_err(|error| format!("ライブラリ「{name}」：{error}"))?;
        let label = |from: &str| format!("ライブラリ {name} の {from}");
        unexpanded.extend(bundle.unexpanded.iter().map(|item| Unexpanded {
            module: item.module.clone(),
            from: label(&item.from),
            problem: item.problem,
        }));
        if has_include(&content) {
            includes.push(label(&root_name));
        }
        includes.extend(bundle.includes.iter().map(|file| label(file)));
        let manifest_dir = package.manifest_path.parent().map(Path::to_path_buf);
        let candidates = finder.candidates(&package.dependencies, manifest_dir.as_deref())?;
        for dependency in package.dependencies.iter().filter(|d| d.kind.is_none()) {
            let is_library = dependency_dir(dependency, manifest_dir.as_deref())
                .is_some_and(|d| candidates.iter().any(|c| c.dir == d));
            if !is_library {
                let mut dependency = dependency.clone();
                if let Some(dir) = dependency_dir(&dependency, manifest_dir.as_deref()) {
                    dependency.path = Some(dir);
                }
                dependencies.push(LibraryDependency {
                    library: name.clone(),
                    dependency,
                });
            }
        }
        let map: Vec<(String, String)> = candidates
            .iter()
            .map(|c| (c.code.clone(), c.code.clone()))
            .collect();
        let (_, used) = analyze(&bundle.source, Some(&name), &map, newline);
        let mut references = Vec::new();
        for candidate in candidates {
            if !used.contains(&candidate.code) {
                continue;
            }
            if !assigned.iter().any(|(d, _)| *d == candidate.dir) {
                let package = finder.package(&candidate.dir)?;
                let inserted = code_name(lib_target(package).map_or(&package.name, |t| &t.name));
                assigned.push((candidate.dir.clone(), inserted));
                queue.push_back(candidate.dir.clone());
            }
            let dependency = package
                .dependencies
                .iter()
                .find(|d| {
                    d.kind.is_none()
                        && dependency_dir(d, manifest_dir.as_deref()).as_ref()
                            == Some(&candidate.dir)
                })
                .cloned()
                .map(|mut d| {
                    d.path = Some(candidate.dir.clone());
                    d
                });
            if let Some(dependency) = dependency {
                references.push((candidate.code, candidate.dir, dependency));
            }
        }
        let mut files = vec![Module {
            name: root_name.clone(),
            path: root.clone(),
            modified_ms: modified_ms(&root),
        }];
        files.extend(bundle.modules);
        pending.push(Pending {
            name,
            dir,
            root_name,
            text: bundle.source,
            references,
            files,
        });
    }
    // 同じ名前で別のライブラリを入れることはできない
    for (i, (dir, name)) in assigned.iter().enumerate() {
        if assigned[..i].iter().any(|(d, n)| n == name && d != dir) {
            return Err(format!(
                "名前「{name}」のライブラリが 2 つあるので、展開できません"
            ));
        }
    }
    // 入れなかったライブラリ（proc-macro など）を、ほかのライブラリから使っていれば、依存として残す（送る前のビルドの確かめのため）
    let included: Vec<&PathBuf> = pending.iter().map(|p| &p.dir).collect();
    let inserted = |dir: &PathBuf| {
        included
            .contains(&dir)
            .then(|| {
                assigned
                    .iter()
                    .find(|(d, _)| d == dir)
                    .map(|(_, n)| n.clone())
            })
            .flatten()
    };
    for library in &pending {
        for (_, dir, dependency) in &library.references {
            if !included.contains(&dir) {
                dependencies.push(LibraryDependency {
                    library: library.name.clone(),
                    dependency: dependency.clone(),
                });
            }
        }
    }
    let main_map: Vec<(String, String)> = main_candidates
        .iter()
        .filter_map(|c| inserted(&c.dir).map(|to| (c.code.clone(), to)))
        .collect();
    let mut source = rewrite(main, None, &main_map, newline);
    let mut libraries_out = Vec::new();
    if !pending.is_empty() && !source.is_empty() && !source.ends_with('\n') {
        source.push_str(newline);
    }
    for library in &pending {
        let map: Vec<(String, String)> = library
            .references
            .iter()
            .filter_map(|(code, dir, _)| inserted(dir).map(|to| (code.clone(), to)))
            .collect();
        let text = rewrite(&library.text, Some(&library.name), &map, newline);
        let name = &library.name;
        let place = finder.place(&library.dir);
        source.push_str(&format!(
            "// ---- 展開：ライブラリ {name}（{place}/{}）----{newline}mod {name} {{{newline}",
            library.root_name
        ));
        source.push_str(&text);
        if !text.is_empty() && !text.ends_with('\n') {
            source.push_str(newline);
        }
        source.push_str(&format!(
            "}}{newline}// ---- ここまで：ライブラリ {name} ----{newline}"
        ));
        libraries_out.push(IncludedLibrary {
            name: name.clone(),
            place,
            files: library.files.clone(),
            dir: library.dir.clone(),
        });
    }
    Ok(Attached {
        source,
        libraries: libraries_out,
        excluded,
        inside,
        dependencies,
        unexpanded,
        includes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!(
                "atcoder-studio-rslib-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // アプリのフォルダの libraries/rust（libs）と、その外（outside）を作る。中身は std だけの小さな偽のもの
    struct Fixture {
        temp: TempDir,
        libs: PathBuf,
        packages: HashMap<PathBuf, Package>,
    }

    fn registry(name: &str, req: &str) -> Dependency {
        Dependency {
            name: name.into(),
            source: Some("registry+https://github.com/rust-lang/crates.io-index".into()),
            kind: None,
            rename: None,
            path: None,
            req: req.into(),
            features: Vec::new(),
            uses_default_features: true,
            optional: false,
            target: None,
        }
    }

    fn path_dep(name: &str, path: &Path, rename: Option<&str>) -> Dependency {
        Dependency {
            source: None,
            rename: rename.map(Into::into),
            path: Some(path.to_path_buf()),
            req: "*".into(),
            ..registry(name, "*")
        }
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let temp = TempDir::new(name);
            std::fs::create_dir_all(temp.0.join("app/libraries/rust")).unwrap();
            std::fs::create_dir_all(temp.0.join("outside")).unwrap();
            let libs = temp.0.join("app/libraries/rust").canonicalize().unwrap();
            Fixture {
                temp,
                libs,
                packages: HashMap::new(),
            }
        }

        fn write(&self, path: &Path, text: &str) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        // dir にライブラリのクレートを置く（files は src からの相対のパスと中身）。kind は lib の対象の種類
        fn library(
            &mut self,
            dir: &Path,
            package: &str,
            lib: &str,
            kind: &str,
            files: &[(&str, &str)],
            dependencies: Vec<Dependency>,
        ) -> PathBuf {
            for (relative, text) in files {
                self.write(&dir.join("src").join(relative), text);
            }
            let dir = dir.canonicalize().unwrap();
            let mut targets = vec![Target {
                name: lib.into(),
                kind: vec![kind.into()],
                src_path: dir.join("src/lib.rs"),
            }];
            if files.iter().any(|(relative, _)| *relative == "../build.rs") {
                targets.push(Target {
                    name: "build-script-build".into(),
                    kind: vec!["custom-build".into()],
                    src_path: dir.join("build.rs"),
                });
            }
            self.packages.insert(
                dir.clone(),
                Package {
                    name: package.into(),
                    manifest_path: dir.join("Cargo.toml"),
                    edition: "2024".into(),
                    targets,
                    dependencies,
                },
            );
            dir
        }

        fn attach(&self, main: &str, deps: &[Dependency]) -> Result<Attached, String> {
            attach(main, deps, Some(&self.libs), |dir: &Path| {
                let dir = dir.canonicalize().map_err(|_| "ない".to_string())?;
                self.packages
                    .get(&dir)
                    .cloned()
                    .ok_or_else(|| "metadata がない".to_string())
            })
        }
    }

    fn file_names(library: &IncludedLibrary) -> Vec<&str> {
        library.files.iter().map(|f| f.name.as_str()).collect()
    }

    // 中身・表示の名前・注意に、絶対パス（ドライブ文字・`\\?\`・テストの一時フォルダ）が入らない
    fn assert_no_absolute_path(fixture: &Fixture, attached: &Attached) {
        let temp = fixture.temp.0.to_string_lossy().into_owned();
        let libs = fixture.libs.to_string_lossy().into_owned();
        let texts = [&attached.source]
            .into_iter()
            .chain(attached.libraries.iter().map(|l| &l.place))
            .chain(
                attached
                    .libraries
                    .iter()
                    .flat_map(|l| l.files.iter().map(|f| &f.name)),
            )
            .chain(attached.excluded.iter().map(|e| &e.place))
            .chain(attached.unexpanded.iter().map(|u| &u.from))
            .chain(attached.includes.iter());
        for text in texts {
            assert!(!text.contains(&temp) && !text.contains(&libs), "{text}");
            assert!(!text.contains(":\\") && !text.contains(":/"), "{text}");
            assert!(!text.contains("\\\\?\\"), "{text}");
        }
    }

    // AC29-02・03・04：main から使っているライブラリを、main の後ろに `mod acd_fake_lib { … }` として入れ、パスを書き換える。
    // ライブラリの中の `mod seg;` も展開する
    #[test]
    fn attaches_a_used_library() {
        let mut fixture = Fixture::new("used");
        let dir = fixture.libs.join("acd_fake_lib");
        let dir = fixture.library(
            &dir,
            "acd_fake_lib",
            "acd_fake_lib",
            "lib",
            &[
                (
                    "lib.rs",
                    "pub mod seg;\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
                ),
                ("seg.rs", "pub fn one() -> i64 {\n    crate::add(0, 1)\n}\n"),
            ],
            Vec::new(),
        );
        let main = "use acd_fake_lib::add;\nfn main() {\n    println!(\"{}\", add(1, 2) + acd_fake_lib::seg::one());\n}\n";
        let attached = fixture
            .attach(main, &[path_dep("acd_fake_lib", &dir, None)])
            .unwrap();
        assert_eq!(
            attached.source,
            "use crate::acd_fake_lib::add;\nfn main() {\n    println!(\"{}\", add(1, 2) + crate::acd_fake_lib::seg::one());\n}\n\
             // ---- 展開：ライブラリ acd_fake_lib（libraries/rust/acd_fake_lib/src/lib.rs）----\n\
             mod acd_fake_lib {\n\
             pub mod seg {\n// ---- 展開：src/seg.rs ----\npub fn one() -> i64 {\n    crate::acd_fake_lib::add(0, 1)\n}\n// ---- ここまで：src/seg.rs ----\n}\n\
             pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\
             }\n\
             // ---- ここまで：ライブラリ acd_fake_lib ----\n"
        );
        assert_eq!(attached.libraries.len(), 1);
        assert_eq!(attached.libraries[0].name, "acd_fake_lib");
        assert_eq!(attached.libraries[0].place, "libraries/rust/acd_fake_lib");
        assert_eq!(
            file_names(&attached.libraries[0]),
            ["src/lib.rs", "src/seg.rs"]
        );
        assert!(
            attached.libraries[0]
                .files
                .iter()
                .all(|f| f.modified_ms.is_some())
        );
        assert_eq!(attached.inside, ["acd_fake_lib"]);
        assert!(attached.excluded.is_empty() && attached.dependencies.is_empty());
        assert_no_absolute_path(&fixture, &attached);
    }

    // 使っていないライブラリは入れない。libraries/rust の中の依存としては数える（注意を出さないため）
    #[test]
    fn leaves_out_unused_libraries() {
        let mut fixture = Fixture::new("unused");
        let dir = fixture.libs.join("acd_fake_lib");
        let dir = fixture.library(
            &dir,
            "acd_fake_lib",
            "acd_fake_lib",
            "lib",
            &[("lib.rs", "pub fn f() {}\n")],
            Vec::new(),
        );
        // 文字列・コメント・別のクレートのパスの中の名前は、使っているとみなさない
        let main = "// acd_fake_lib::f();\nfn main() {\n    let _ = \"acd_fake_lib::f\";\n    other::acd_fake_lib::f();\n}\n";
        let attached = fixture
            .attach(main, &[path_dep("acd_fake_lib", &dir, None)])
            .unwrap();
        assert_eq!(attached.source, main);
        assert!(attached.libraries.is_empty());
        assert_eq!(attached.inside, ["acd_fake_lib"]);
    }

    // 足す条件 e：ライブラリの中の書き換え。変えないもの（pub(crate)・crate 単独・文字列・コメント・raw 文字列の中）と、変えるもの（use crate::{a, b}・$crate）
    #[test]
    fn rewrites_crate_paths_inside_a_library() {
        let text = "use crate::{a, b};\npub(crate) fn f() -> i32 {\n    // crate::c\n    let _ = \"crate::s\";\n    let _ = r#\"crate::r\"#;\n    crate::a::g() + crate :: b::h()\n}\npub(in crate::a) fn k() {}\nextern crate alloc;\nmacro_rules! m {\n    () => {\n        $crate::a::g()\n    };\n}\n";
        assert_eq!(
            rewrite(text, Some("mylib"), &[], "\n"),
            "use crate::mylib::{a, b};\npub(crate) fn f() -> i32 {\n    // crate::c\n    let _ = \"crate::s\";\n    let _ = r#\"crate::r\"#;\n    crate::mylib::a::g() + crate ::mylib:: b::h()\n}\npub(in crate::mylib::a) fn k() {}\nextern crate alloc;\nmacro_rules! m {\n    () => {\n        $crate::mylib::a::g()\n    };\n}\n"
        );
    }

    // 足す条件 e：main の中の書き換え。パスの頭の名前・`::名前::`・`use 名前` は変え、別のクレートのパスの中・フィールド・文字列・コメント・use の組の中は変えない
    #[test]
    fn rewrites_library_paths_in_main() {
        let map = [("mylib".to_string(), "mylib".to_string())];
        let text = "use mylib;\nuse mylib::seg::Seg;\npub use mylib as lib;\nuse other::{mylib::x};\nextern crate mylib;\nfn main() {\n    let a = ::mylib::f();\n    let b = other::mylib::g();\n    let c = s.mylib;\n    let d: Vec<mylib::T> = vec![];\n    let e = \"mylib::f\";\n    // mylib::f\n    mylib::m!();\n    let mylib = 1;\n    $crate::mylib::f();\n}\n";
        assert_eq!(
            rewrite(text, None, &map, "\n"),
            "use crate::mylib;\nuse crate::mylib::seg::Seg;\npub use crate::mylib as lib;\nuse other::{mylib::x};\n\nfn main() {\n    let a = crate::mylib::f();\n    let b = other::mylib::g();\n    let c = s.mylib;\n    let d: Vec<crate::mylib::T> = vec![];\n    let e = \"mylib::f\";\n    // mylib::f\n    crate::mylib::m!();\n    let mylib = 1;\n    $crate::mylib::f();\n}\n"
        );
    }

    // F13 の 11：`#[macro_export]` は属性を外して `pub(crate) use` で出す。サブモジュールのものは、ライブラリの根にも出す
    #[test]
    fn exports_macros_inside_the_library() {
        let text = "#[macro_export]\nmacro_rules! chmin {\n    ($a:expr, $b:expr) => {\n        $crate::min_of($a, $b)\n    };\n}\npub mod util {\n    #[doc(hidden)]\n    #[macro_export]\n    macro_rules! twice (($x:expr) => { $crate::util::double($x) });\n    pub fn double(x: i64) -> i64 {\n        x * 2\n    }\n}\n";
        assert_eq!(
            rewrite(text, Some("mylib"), &[], "\n"),
            "\nmacro_rules! chmin {\n    ($a:expr, $b:expr) => {\n        $crate::mylib::min_of($a, $b)\n    };\n}\npub(crate) use chmin;\npub mod util {\n    #[doc(hidden)]\n    \n    macro_rules! twice (($x:expr) => { $crate::mylib::util::double($x) });\npub(crate) use twice;\n    pub fn double(x: i64) -> i64 {\n        x * 2\n    }\n}\npub(crate) use self::util::twice;\n"
        );
    }

    // AC29-06：ライブラリ A が B を使う（A は B を名前を変えて bb で読む）。main は A だけを使う。B は lib の名前で入れる
    #[test]
    fn attaches_a_library_used_by_a_library() {
        let mut fixture = Fixture::new("chain");
        let b = fixture.libs.join("acd_fake_b");
        let b = fixture.library(
            &b,
            "acd-fake-b",
            "acd_fake_b",
            "lib",
            &[(
                "lib.rs",
                "pub fn f() -> i32 {\n    crate::g()\n}\nfn g() -> i32 {\n    2\n}\n",
            )],
            Vec::new(),
        );
        let a = fixture.libs.join("group/acd_fake_a");
        let a = fixture.library(
            &a,
            "acd_fake_a",
            "acd_fake_a",
            "lib",
            &[("lib.rs", "pub fn h() -> i32 {\n    bb::f() + 1\n}\n")],
            vec![path_dep("acd-fake-b", &b, Some("bb"))],
        );
        let main = "fn main() {\n    println!(\"{}\", acd_fake_a::h());\n}\n";
        let attached = fixture
            .attach(main, &[path_dep("acd_fake_a", &a, None)])
            .unwrap();
        let names: Vec<_> = attached.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["acd_fake_a", "acd_fake_b"]);
        assert_eq!(
            attached.libraries[0].place,
            "libraries/rust/group/acd_fake_a"
        );
        assert!(attached.source.contains("    crate::acd_fake_b::f() + 1\n"));
        assert!(attached.source.contains("    crate::acd_fake_b::g()\n"));
        assert!(attached.source.contains("mod acd_fake_b {\n"));
        assert!(attached.dependencies.is_empty());
        assert_no_absolute_path(&fixture, &attached);
    }

    // AC29-11：proc-macro・build.rs のあるライブラリは入れない（書き換えもしない）
    #[test]
    fn excludes_proc_macro_and_build_script_libraries() {
        let mut fixture = Fixture::new("excluded");
        let pm = fixture.libs.join("acd_fake_pm");
        let pm = fixture.library(
            &pm,
            "acd_fake_pm",
            "acd_fake_pm",
            "proc-macro",
            &[("lib.rs", "")],
            Vec::new(),
        );
        let bs = fixture.libs.join("acd_fake_bs");
        let bs = fixture.library(
            &bs,
            "acd_fake_bs",
            "acd_fake_bs",
            "lib",
            &[
                ("lib.rs", "pub fn f() {}\n"),
                ("../build.rs", "fn main() {}\n"),
            ],
            Vec::new(),
        );
        let main = "use acd_fake_pm::Thing;\nfn main() {\n    acd_fake_bs::f();\n}\n";
        let attached = fixture
            .attach(
                main,
                &[
                    path_dep("acd_fake_pm", &pm, None),
                    path_dep("acd_fake_bs", &bs, None),
                ],
            )
            .unwrap();
        assert_eq!(attached.source, main);
        assert!(attached.libraries.is_empty());
        assert_eq!(
            attached.excluded,
            [
                ExcludedLibrary {
                    name: "acd_fake_pm".into(),
                    place: "libraries/rust/acd_fake_pm".into(),
                    problem: LibraryProblem::ProcMacro
                },
                ExcludedLibrary {
                    name: "acd_fake_bs".into(),
                    place: "libraries/rust/acd_fake_bs".into(),
                    problem: LibraryProblem::BuildScript
                },
            ]
        );
        assert_no_absolute_path(&fixture, &attached);
    }

    // AC29-11：libraries/rust の外のパスの依存は、ライブラリとして扱わない（今までどおり注意の対象）
    #[test]
    fn does_not_attach_path_dependencies_outside() {
        let mut fixture = Fixture::new("outside");
        let dir = fixture.temp.0.join("outside/acd_fake_out");
        let dir = fixture.library(
            &dir,
            "acd_fake_out",
            "acd_fake_out",
            "lib",
            &[("lib.rs", "pub fn f() {}\n")],
            Vec::new(),
        );
        let main = "fn main() {\n    acd_fake_out::f();\n}\n";
        let attached = fixture
            .attach(main, &[path_dep("acd_fake_out", &dir, None)])
            .unwrap();
        assert_eq!(attached.source, main);
        assert!(attached.libraries.is_empty() && attached.inside.is_empty());
    }

    // F13 の 13：libraries/rust の中のリンク（Windows はジャンクション）が外を指すものは、外として扱う
    #[test]
    fn does_not_attach_a_library_linked_from_outside() {
        let mut fixture = Fixture::new("link");
        let real = fixture.temp.0.join("outside/acd_fake_real");
        fixture.library(
            &real,
            "acd_fake_real",
            "acd_fake_real",
            "lib",
            &[("lib.rs", "pub fn f() {}\n")],
            Vec::new(),
        );
        let link = fixture.libs.join("acd_fake_link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        #[cfg(windows)]
        let _junction = crate::win::TestJunction::new(&link, &real);
        let main = "fn main() {\n    acd_fake_real::f();\n}\n";
        let attached = fixture
            .attach(main, &[path_dep("acd_fake_real", &link, None)])
            .unwrap();
        assert_eq!(attached.source, main);
        assert!(attached.libraries.is_empty() && attached.inside.is_empty());
    }

    // 入れたライブラリの依存（crates.io・git・外のパス）を返す（AC29-07 の注意と、送る前のビルドの確かめに使う）。dev の依存は返さない
    #[test]
    fn lists_dependencies_of_attached_libraries() {
        let mut fixture = Fixture::new("deps");
        let dir = fixture.libs.join("acd_fake_lib");
        let outside = fixture.temp.0.join("outside");
        let mut dev = registry("acd_fake_dev", "1");
        dev.kind = Some("dev".into());
        let dir = fixture.library(
            &dir,
            "acd_fake_lib",
            "acd_fake_lib",
            "lib",
            &[("lib.rs", "pub fn f() {}\n")],
            vec![
                registry("acd_fake_crate", "=1.0.0"),
                dev,
                path_dep("acd_fake_path", &outside, None),
            ],
        );
        let attached = fixture
            .attach(
                "fn main() { acd_fake_lib::f(); }\n",
                &[path_dep("acd_fake_lib", &dir, None)],
            )
            .unwrap();
        let listed: Vec<_> = attached
            .dependencies
            .iter()
            .map(|d| (d.library.as_str(), d.dependency.name.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                ("acd_fake_lib", "acd_fake_crate"),
                ("acd_fake_lib", "acd_fake_path")
            ]
        );
    }

    // ライブラリの中の展開できない `mod` と include! は、ライブラリの名前を付けて返す。両方の形があるときは誤り
    #[test]
    fn reports_modules_inside_a_library() {
        let mut fixture = Fixture::new("modules");
        let dir = fixture.libs.join("acd_fake_lib");
        let dir = fixture.library(
            &dir,
            "acd_fake_lib",
            "acd_fake_lib",
            "lib",
            &[
                ("lib.rs", "mod missing;\npub mod data;\npub fn f() {}\n"),
                ("data.rs", "pub const D: &str = include_str!(\"d.txt\");\n"),
            ],
            Vec::new(),
        );
        let deps = [path_dep("acd_fake_lib", &dir, None)];
        let attached = fixture
            .attach("fn main() { acd_fake_lib::f(); }\n", &deps)
            .unwrap();
        assert_eq!(attached.unexpanded.len(), 1);
        assert_eq!(attached.unexpanded[0].module, "missing");
        assert_eq!(
            attached.unexpanded[0].from,
            "ライブラリ acd_fake_lib の src/lib.rs"
        );
        assert_eq!(
            attached.includes,
            ["ライブラリ acd_fake_lib の src/data.rs"]
        );
        assert_no_absolute_path(&fixture, &attached);
        fixture.write(&dir.join("src/data/mod.rs"), "");
        let error = fixture
            .attach("fn main() { acd_fake_lib::f(); }\n", &deps)
            .unwrap_err();
        assert!(
            error.contains("acd_fake_lib") && error.contains("両方"),
            "{error}"
        );
        assert!(
            !error.contains(&*fixture.temp.0.to_string_lossy()),
            "{error}"
        );
    }

    // CRLF の main では、足す行・目印のコメントも CRLF。ライブラリの頭の BOM は外し、中身の改行は変えない
    #[test]
    fn follows_the_newline_of_main_and_strips_the_bom() {
        let mut fixture = Fixture::new("crlf");
        let dir = fixture.libs.join("acd_fake_lib");
        let dir = fixture.library(
            &dir,
            "acd_fake_lib",
            "acd_fake_lib",
            "lib",
            &[("lib.rs", "\u{feff}pub fn f() {}\n")],
            Vec::new(),
        );
        let attached = fixture
            .attach(
                "fn main() {\r\n    acd_fake_lib::f();\r\n}",
                &[path_dep("acd_fake_lib", &dir, None)],
            )
            .unwrap();
        assert_eq!(
            attached.source,
            "fn main() {\r\n    crate::acd_fake_lib::f();\r\n}\r\n// ---- 展開：ライブラリ acd_fake_lib（libraries/rust/acd_fake_lib/src/lib.rs）----\r\nmod acd_fake_lib {\r\npub fn f() {}\n}\r\n// ---- ここまで：ライブラリ acd_fake_lib ----\r\n"
        );
    }

    // Windows：依存のパスの大文字と小文字が実際と違っても、libraries/rust の中と分かる
    #[cfg(windows)]
    #[test]
    fn finds_a_library_written_in_another_case_on_windows() {
        let mut fixture = Fixture::new("case");
        let dir = fixture.libs.join("acd_fake_lib");
        fixture.library(
            &dir,
            "acd_fake_lib",
            "acd_fake_lib",
            "lib",
            &[("lib.rs", "pub fn f() {}\n")],
            Vec::new(),
        );
        let written = fixture.libs.join("ACD_FAKE_LIB");
        let attached = fixture
            .attach(
                "fn main() { acd_fake_lib::f(); }\n",
                &[path_dep("acd_fake_lib", &written, None)],
            )
            .unwrap();
        assert_eq!(attached.libraries.len(), 1);
        assert_eq!(attached.libraries[0].place, "libraries/rust/acd_fake_lib");
    }

    // AC29-01：libraries/rust を作り、写して使う行は `mylib = { path = "<アプリのフォルダ>/libraries/rust/mylib" }`。
    // `/` 区切りで `\\?\` がなく、手元の cargo が読める（名前を偽のものにして確かめる）
    #[test]
    fn makes_the_library_folder_and_a_dependency_line() {
        let temp = TempDir::new("folder");
        let app = temp.0.join("app");
        std::fs::create_dir_all(&app).unwrap();
        let app = app.canonicalize().unwrap();
        assert_eq!(library_dir(&app), None);
        let dir = ensure_library_dir(&app).unwrap();
        assert!(dir.is_dir() && dir.ends_with("libraries/rust"), "{dir:?}");
        assert_eq!(library_dir(&app), Some(app.join(LIBRARY_DIR)));
        let line = dependency_template(&app);
        let expected_path = format!(
            "{}/libraries/rust/mylib",
            crate::rust_check::plain_path(&app)
        );
        assert_eq!(line, format!("mylib = {{ path = \"{expected_path}\" }}"));
        assert!(!line.contains('\\') && !line.contains("//?/"), "{line}");
        let lib = dir.join("acd_fake_lib");
        std::fs::create_dir_all(lib.join("src")).unwrap();
        std::fs::write(
            lib.join("Cargo.toml"),
            "[package]\nname = \"acd_fake_lib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        std::fs::write(lib.join("src/lib.rs"), "").unwrap();
        let main = temp.0.join("main");
        std::fs::create_dir_all(main.join("src")).unwrap();
        std::fs::write(
            main.join("Cargo.toml"),
            format!(
                "[package]\nname = \"acd_fake_main\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{}\n\n[workspace]\n",
                line.replace("mylib", "acd_fake_lib")
            ),
        )
        .unwrap();
        std::fs::write(main.join("src/main.rs"), "fn main() {}\n").unwrap();
        let main = main.canonicalize().unwrap();
        let cargo = crate::toolchain::find_cargo().unwrap();
        let metadata = crate::toolchain::metadata_json(&cargo, &main).unwrap();
        let package = package_in(&metadata, &main).unwrap();
        let path = package.dependencies[0].path.clone().unwrap();
        assert_eq!(path.canonicalize().unwrap(), lib.canonicalize().unwrap());
    }

    // package_in：manifest_path のフォルダが dir のパッケージを取り出す
    #[test]
    fn reads_a_package_from_metadata() {
        let fixture = Fixture::new("meta");
        let dir = fixture.temp.0.join("outside");
        let manifest = dir.join("Cargo.toml");
        let json = serde_json::json!({
            "packages": [{
                "name": "acd-fake-pkg",
                "manifest_path": manifest,
                "edition": "2021",
                "targets": [{"name": "acd_fake_named", "kind": ["lib"], "src_path": dir.join("src/lib.rs")}],
                "dependencies": [{"name": "acd_fake_crate", "source": null, "req": "^1", "kind": null, "rename": "x", "optional": false,
                                  "uses_default_features": false, "features": ["f"], "target": null, "path": dir.join("../x")}]
            }],
            "workspace_root": dir
        })
        .to_string();
        let package = package_in(&json, &dir).unwrap();
        assert_eq!(package.name, "acd-fake-pkg");
        assert_eq!(package.edition, "2021");
        assert_eq!(package.targets[0].name, "acd_fake_named");
        let dependency = &package.dependencies[0];
        assert_eq!(dependency.rename.as_deref(), Some("x"));
        assert!(!dependency.uses_default_features);
        assert_eq!(dependency.features, ["f"]);
        assert!(package_in(&json, &fixture.libs).is_err());
    }

    // AC29-05・06：本物の Cargo.toml と cargo metadata（--no-deps --offline）で見つけ、まとめたものが手元の rustc で
    // `--edition 2024` でコンパイルでき、動く。ライブラリは `crate::`・`$crate` のマクロ・`#[macro_export]`（根とサブモジュール）・
    // 別ファイルの mod・名前を変えたライブラリ同士・パッケージの名前と lib の名前が違うもの（ac-library-rs の形）を使う。
    // パスの依存は `/` 区切りの絶対パス（設定の画面の写して使う行と同じ形）と、`../` の相対パスで書く。出力はテストの一時フォルダの中だけ
    #[test]
    fn bundles_real_crates_and_compiles_with_local_rustc() {
        let fixture = Fixture::new("real");
        // `\\?\` を外し、`/` でつなぐ（canonicalize した `\\?\` の形は、cargo が読めない。OS に依らない関数を使う）
        let slash = |path: &Path| crate::rust_check::plain_path(path);
        let b = fixture.libs.join("acd_fake_b");
        let a = fixture.libs.join("acd_fake_a");
        fixture.write(
            &b.join("Cargo.toml"),
            "[package]\nname = \"acd-fake-pkg-b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\nname = \"acd_fake_named_b\"\n",
        );
        fixture.write(
            &b.join("src/lib.rs"),
            "pub fn three() -> i64 {\n    crate::inner::three()\n}\nmod inner {\n    pub fn three() -> i64 {\n        3\n    }\n}\n",
        );
        fixture.write(
            &a.join("Cargo.toml"),
            "[package]\nname = \"acd_fake_a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbb = { package = \"acd-fake-pkg-b\", path = \"../acd_fake_b\" }\n",
        );
        fixture.write(
            &a.join("src/lib.rs"),
            "pub mod seg;\n#[macro_export]\nmacro_rules! add3 {\n    ($x:expr) => {\n        $crate::seg::plus($x, $crate::three())\n    };\n}\npub fn three() -> i64 {\n    bb::three()\n}\npub fn twice(x: i64) -> i64 {\n    crate::double!(x)\n}\npub mod util {\n    #[macro_export]\n    macro_rules! double {\n        ($x:expr) => {\n            $x * 2\n        };\n    }\n}\n",
        );
        fixture.write(
            &a.join("src/seg.rs"),
            "pub fn plus(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
        );
        let pkg = fixture.temp.0.join("ws/pkg");
        fixture.write(
            &pkg.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"acd_fake_main\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nacd_fake_a = {{ path = \"{}\" }}\n\n[workspace]\n",
                slash(&a)
            ),
        );
        let main = "use acd_fake_a::seg;\nfn main() {\n    println!(\"{} {} {}\", acd_fake_a::add3!(1), acd_fake_a::twice(5), seg::plus(1, 1));\n}\n";
        fixture.write(&pkg.join("src/main.rs"), main);
        let cargo = crate::toolchain::find_cargo()
            .expect("cargo が見つからないので、cargo metadata での見つけ方を確かめられない");
        let read = |dir: &Path| -> Result<Package, String> {
            let dir = dir.canonicalize().map_err(|_| "ない".to_string())?;
            package_in(&crate::toolchain::metadata_json(&cargo, &dir)?, &dir)
        };
        let package = read(&pkg).unwrap();
        let attached = attach(main, &package.dependencies, Some(&fixture.libs), read).unwrap();
        let names: Vec<_> = attached.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["acd_fake_a", "acd_fake_named_b"]);
        assert_no_absolute_path(&fixture, &attached);
        let out = fixture.temp.0.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("main.rs"), &attached.source).unwrap();
        let rustc = crate::toolchain::rustc_beside(&cargo);
        let program = out.join(format!("bundled{}", std::env::consts::EXE_SUFFIX));
        let output = crate::toolchain::cargo_command(&rustc, &out)
            .args(["--edition", "2024", "--crate-type", "bin", "-o"])
            .arg(&program)
            .arg("main.rs")
            .output()
            .expect("rustc を起動できない");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stderr),
            attached.source
        );
        let run = crate::process::command(&program).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "4 10 2");
    }
}
