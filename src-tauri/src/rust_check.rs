// Rust の送る前のビルドの確かめ（Phase 29 作業 2。D-251。Windows 版で新しく書いた。元の版のコードは写していない）
//
// - モジュール（Phase 28）かライブラリ（Phase 29）を展開した Rust の提出は、送る前に、展開したものを
//   パッケージの target/atcoder-studio-check/ の作業用のパッケージで `cargo build --release --offline --quiet` して確かめる
// - 作業用のパッケージの Cargo.toml は、問題とライブラリの依存から作る（F13 の 2・3）。Cargo.lock は写す（`--locked` は付けない。F13 の 7）。
//   [profile] は写さない（F13 の 8）。パスの依存は、`\\?\` を外した `/` 区切りの絶対パスで書く（足す条件 d）
// - `--target-dir` はサンプルテストと同じ場所（CARGO_TARGET_DIR があればそのまま、なければパッケージの target/。F13 の 4）
// - 時間の上限は 120 秒（F13 の 5）。超えたら process::run が子孫ごと止める（足す条件 b。C++ の文法の確かめと同じ止め方）
// - 問題のパッケージの Cargo.toml・Cargo.lock・src は書き換えない。書くのは target/（か CARGO_TARGET_DIR）の中だけ（足す条件 a）
// - エラーは標準エラーの頭の 30 行と「ほか …行」（F13 の 9）。パッケージなどの絶対パスは相対の形に置き換える（足す条件 c）

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::rust_library::Dependency;

// 作業用のパッケージのフォルダの名前（パッケージの target/ の下）と、パッケージの名前
pub const CHECK_DIR: &str = "atcoder-studio-check";
const CHECK_PACKAGE: &str = "atcoder-studio-check";
// 時間の上限（F13 の 5）
pub const CHECK_LIMIT: Duration = Duration::from_secs(120);
// エラーの文の行の数（F13 の 9）
const CHECK_LINES: usize = 30;

// 確かめに使うもの（submit.rs の prepare が決める）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    // 問題のパッケージのフォルダ（canonicalize 済み）
    pub package_dir: PathBuf,
    // 問題のパッケージの edition
    pub edition: String,
    // 作業用のパッケージに書く依存（入れたライブラリは除く。パスは絶対パス）
    pub dependencies: Vec<Dependency>,
    // 写す Cargo.lock（なければ None）
    pub lock: Option<PathBuf>,
    // アプリのフォルダの libraries/rust（エラーの文のパスを隠すため。なければ None）
    pub libraries: Option<PathBuf>,
}

// 表示・Cargo.toml に書くパス（Windows では `\\?\` を外す。区切りは `/`）
pub(crate) fn plain_path(path: &Path) -> String {
    #[cfg(windows)]
    let path = crate::trust::without_verbatim(path);
    path.to_string_lossy().replace('\\', "/")
}

// TOML のふつうの文字列
pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// `git+https://…?branch=x#rev` を（URL、branch・tag・rev の組）に分ける
fn git_parts(source: &str) -> Option<(String, Vec<(String, String)>)> {
    let rest = source.strip_prefix("git+")?;
    let (rest, fragment) = match rest.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (rest, None),
    };
    let (url, query) = match rest.split_once('?') {
        Some((url, query)) => (url, Some(query)),
        None => (rest, None),
    };
    let mut refs: Vec<(String, String)> = query
        .into_iter()
        .flat_map(|query| query.split('&'))
        .filter_map(|pair| pair.split_once('='))
        .filter(|(key, _)| matches!(*key, "branch" | "tag" | "rev"))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    if let Some(rev) = fragment {
        refs.retain(|(key, _)| key != "rev");
        refs.push(("rev".to_string(), rev.to_string()));
    }
    Some((url.to_string(), refs))
}

// Cargo.toml の依存の 1 行
pub fn dependency_line(dependency: &Dependency) -> String {
    let key = dependency.rename.as_deref().unwrap_or(&dependency.name);
    let mut parts = Vec::new();
    if dependency.rename.is_some() {
        parts.push(format!("package = {}", quoted(&dependency.name)));
    }
    let git = dependency.source.as_deref().and_then(git_parts);
    if let Some(path) = &dependency.path {
        parts.push(format!("path = {}", quoted(&plain_path(path))));
    } else if let Some((url, refs)) = &git {
        parts.push(format!("git = {}", quoted(url)));
        for (key, value) in refs {
            parts.push(format!("{key} = {}", quoted(value)));
        }
    }
    let has_req = !dependency.req.is_empty() && dependency.req != "*";
    if has_req || (dependency.path.is_none() && git.is_none()) {
        let req = if has_req {
            dependency.req.as_str()
        } else {
            "*"
        };
        parts.push(format!("version = {}", quoted(req)));
    }
    if !dependency.features.is_empty() {
        let features: Vec<String> = dependency.features.iter().map(|f| quoted(f)).collect();
        parts.push(format!("features = [{}]", features.join(", ")));
    }
    if !dependency.uses_default_features {
        parts.push("default-features = false".to_string());
    }
    format!("{} = {{ {} }}", quoted(key), parts.join(", "))
}

// 作業用のパッケージの Cargo.toml。通常の依存だけを書く。同じキーは最初のもの（問題のパッケージの依存が先）
pub fn manifest(edition: &str, dependencies: &[Dependency]) -> String {
    let edition = if edition.is_empty() { "2024" } else { edition };
    let mut out = format!(
        "[package]\nname = {}\nversion = \"0.1.0\"\nedition = {}\npublish = false\n",
        quoted(CHECK_PACKAGE),
        quoted(edition)
    );
    let mut seen: Vec<(Option<&str>, &str)> = Vec::new();
    let mut sections: Vec<(Option<&str>, Vec<String>)> = vec![(None, Vec::new())];
    for dependency in dependencies.iter().filter(|d| d.kind.is_none()) {
        let target = dependency.target.as_deref();
        let key = dependency.rename.as_deref().unwrap_or(&dependency.name);
        if seen.contains(&(target, key)) {
            continue;
        }
        seen.push((target, key));
        let line = dependency_line(dependency);
        match sections.iter_mut().find(|(t, _)| *t == target) {
            Some((_, lines)) => lines.push(line),
            None => sections.push((target, vec![line])),
        }
    }
    for (target, lines) in sections {
        match target {
            None => out.push_str("\n[dependencies]\n"),
            Some(target) => out.push_str(&format!("\n[target.{}.dependencies]\n", quoted(target))),
        }
        for line in lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.push_str(
        "\n# AtCoder Studio が、送る前のビルドの確かめに使う（毎回書き直す）。上の問題のパッケージのワークスペースに入らないように、このパッケージだけのワークスペースにする\n[workspace]\n",
    );
    out
}

// text の中の places のパスを、置き換えの文字にする（`\\?\` の有無・`/` と `\`・ASCII の大文字と小文字の違いも）。長いものから
pub fn mask_paths(text: &str, places: &[(&Path, &str)]) -> String {
    let mut pairs: Vec<(String, &str)> = Vec::new();
    for (path, to) in places {
        let raw = path.to_string_lossy().into_owned();
        let plain = plain_path(path);
        for base in [raw.clone(), plain.clone(), plain.replace('/', "\\")] {
            for variant in [
                base.clone(),
                base.replace('\\', "/"),
                format!(r"\\?\{}", base.replace('/', "\\")),
            ] {
                let variant = variant.trim_end_matches(['/', '\\']).to_string();
                if variant.len() > 3 && !pairs.iter().any(|(v, _)| *v == variant) {
                    pairs.push((variant, to));
                }
            }
        }
    }
    pairs.sort_by_key(|(variant, _)| std::cmp::Reverse(variant.len()));
    let mut out = text.to_string();
    for (variant, to) in pairs {
        out = replace_ignoring_ascii_case(&out, &variant, to);
    }
    out
}

fn replace_ignoring_ascii_case(text: &str, from: &str, to: &str) -> String {
    let lower_text = text.to_ascii_lowercase();
    let lower_from = from.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut at = 0;
    while let Some(found) = lower_text[at..].find(&lower_from) {
        let start = at + found;
        out.push_str(&text[last..start]);
        out.push_str(to);
        last = start + from.len();
        at = last;
    }
    out.push_str(&text[last..]);
    out
}

// text の頭の count 行。残りがあれば「ほか N 行」を足す
fn head_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut shown = lines
        .iter()
        .take(count)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    if lines.len() > count {
        shown.push_str(&format!("\n（ほか {} 行）", lines.len() - count));
    }
    shown
}

// 送る前のビルドの確かめ。通らなければ、送らなかった理由
pub fn check_build(cargo: &Path, plan: &Plan, source: &str) -> Result<(), String> {
    check_build_with(cargo, plan, source, CHECK_LIMIT)
}

fn check_build_with(
    cargo: &Path,
    plan: &Plan,
    source: &str,
    limit: Duration,
) -> Result<(), String> {
    use crate::process::{Limits, Outcome};
    let target = plan.package_dir.join("target");
    let work = target.join(CHECK_DIR);
    let fail = |what: &str, error: std::io::Error| {
        format!("送る前のビルドの確かめの{what}：{error}。提出しません")
    };
    std::fs::create_dir_all(work.join("src"))
        .map_err(|e| fail("場所（target/）を作れません", e))?;
    std::fs::write(
        work.join("Cargo.toml"),
        manifest(&plan.edition, &plan.dependencies),
    )
    .map_err(|e| fail("Cargo.toml を書けません", e))?;
    std::fs::write(work.join("src/main.rs"), source)
        .map_err(|e| fail("src/main.rs を書けません", e))?;
    let lock = work.join("Cargo.lock");
    match plan.lock.as_deref().filter(|lock| lock.is_file()) {
        Some(from) => {
            std::fs::copy(from, &lock).map_err(|e| fail("Cargo.lock を写せません", e))?;
        }
        None => {
            let _ = std::fs::remove_file(&lock);
        }
    }
    let mut command = crate::toolchain::cargo_command(cargo, &work);
    command.args(["build", "--release", "--offline", "--quiet"]);
    // サンプルテストと同じ場所に出し、依存を使い回す（CARGO_TARGET_DIR があれば、cargo がそれを使う）
    let env_target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    if env_target.is_none() {
        command.arg("--target-dir").arg(&target);
    }
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let result = crate::process::run(
        command,
        None,
        &Limits {
            time: Some(limit),
            output: crate::process::OUTPUT_LIMIT,
            memory: None,
        },
        &cancel,
        |_, _| {},
    )
    .map_err(|error| format!("送る前のビルドの確かめの cargo を{error}。提出しません"))?;
    match result.outcome {
        Outcome::Exited(0) => Ok(()),
        Outcome::Exited(_) => {
            let stderr = String::from_utf8_lossy(&result.stderr);
            let mut places: Vec<(&Path, &str)> = vec![
                (work.as_path(), "."),
                (plan.package_dir.as_path(), "<パッケージのフォルダ>"),
            ];
            if let Some(libraries) = plan.libraries.as_deref() {
                places.push((libraries, "<アプリのフォルダ>/libraries/rust"));
            }
            if let Some(env_target) = env_target.as_deref() {
                places.push((env_target, "<CARGO_TARGET_DIR>"));
            }
            let shown = mask_paths(&head_lines(&stderr, CHECK_LINES), &places);
            let hint = if stderr.contains("--offline") || stderr.contains("offline mode") {
                "\n（依存のクレートが手元にないかもしれません。先にサンプルテストでビルドして、依存を取ってきてください）"
            } else {
                ""
            };
            Err(format!(
                "展開したもののビルドが通らないので、提出しません（src/main.rs の行番号は展開したあとのものです）\n{shown}{hint}"
            ))
        }
        Outcome::TimedOut => Err(format!(
            "展開したもののビルドの確かめが {} 秒で終わらないので、提出しません",
            limit.as_secs()
        )),
        other => Err(format!(
            "展開したもののビルドの確かめが異常に終わったので、提出しません（{other:?}）"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!(
                "atcoder-studio-rscheck-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir.canonicalize().unwrap())
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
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

    fn cargo() -> PathBuf {
        crate::toolchain::find_cargo()
            .expect("cargo が見つからないので、送る前のビルドの確かめを試せない")
    }

    fn hash(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap()
    }

    // 作業用のパッケージの Cargo.toml：パッケージの名前と lib の名前が違うもの（ac-library-rs の形）はパッケージの名前のキーで、
    // 名前を変えたものは package、パスは `/` 区切りの絶対パス（`\\?\` なし）、git は rev、features・default-features・target。dev は書かない。同じキーは最初のもの
    #[test]
    fn writes_the_check_manifest() {
        let temp = TempDir::new("manifest");
        let mut renamed = registry("acd-fake-real", "^1.2");
        renamed.rename = Some("acd_fake_alias".into());
        renamed.features = vec!["acd_fake_feature".into()];
        renamed.uses_default_features = false;
        let mut path = registry("acd_fake_path", "*");
        path.source = None;
        path.path = Some(temp.0.join("acd_fake_path"));
        let mut git = registry("acd_fake_git", "*");
        git.source = Some("git+https://example.invalid/acd/fake?branch=main#0123abcd".into());
        let mut dev = registry("acd_fake_dev", "1");
        dev.kind = Some("dev".into());
        let mut windows_only = registry("acd_fake_win", "=0.1.0");
        windows_only.target = Some("cfg(windows)".into());
        let text = manifest(
            "2024",
            &[
                registry("ac-library-rs", "=0.2.0"),
                renamed,
                path,
                git,
                dev,
                windows_only,
                registry("ac-library-rs", "=9.9.9"),
            ],
        );
        let path_text = plain_path(&temp.0.join("acd_fake_path"));
        assert!(
            !path_text.contains('\\') && !path_text.starts_with("//?/"),
            "{path_text}"
        );
        assert_eq!(
            text,
            format!(
                "[package]\nname = \"atcoder-studio-check\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
                 [dependencies]\n\
                 \"ac-library-rs\" = {{ version = \"=0.2.0\" }}\n\
                 \"acd_fake_alias\" = {{ package = \"acd-fake-real\", version = \"^1.2\", features = [\"acd_fake_feature\"], default-features = false }}\n\
                 \"acd_fake_path\" = {{ path = \"{path_text}\" }}\n\
                 \"acd_fake_git\" = {{ git = \"https://example.invalid/acd/fake\", branch = \"main\", rev = \"0123abcd\" }}\n\
                 \n[target.\"cfg(windows)\".dependencies]\n\
                 \"acd_fake_win\" = {{ version = \"=0.1.0\" }}\n\
                 \n# AtCoder Studio が、送る前のビルドの確かめに使う（毎回書き直す）。上の問題のパッケージのワークスペースに入らないように、このパッケージだけのワークスペースにする\n[workspace]\n"
            )
        );
    }

    // 足す条件 c：エラーの文の絶対パス（`\\?\` の有無・`/` と `\`・大文字と小文字の違い）を、相対の形にする
    #[test]
    fn masks_absolute_paths_in_messages() {
        let temp = TempDir::new("mask");
        let package = temp.0.join("pkg");
        let work = package.join("target").join(CHECK_DIR);
        let raw = work.to_string_lossy().into_owned();
        let plain = plain_path(&work);
        let text = format!(
            "error: a\n --> {raw}\\src\\main.rs:1:1\nnote: {plain}/src/main.rs\nnote: {}\\x.rs\nnote: {}/y.rs\n",
            plain.replace('/', "\\").to_ascii_uppercase(),
            plain_path(&package)
        );
        let masked = mask_paths(
            &text,
            &[
                (work.as_path(), "."),
                (package.as_path(), "<パッケージのフォルダ>"),
            ],
        );
        let temp_plain = plain_path(&temp.0);
        assert!(
            !masked
                .to_ascii_lowercase()
                .contains(&temp_plain.to_ascii_lowercase())
                && !masked
                    .to_ascii_lowercase()
                    .contains(&temp_plain.replace('/', "\\").to_ascii_lowercase()),
            "{masked}"
        );
        assert!(
            masked.contains(".\\src\\main.rs:1:1")
                && masked.contains("<パッケージのフォルダ>/y.rs"),
            "{masked}"
        );
    }

    // 送る前のビルドが通る（std だけの偽のもの）。足す条件 a：問題のパッケージの Cargo.toml・Cargo.lock・src は変わらない。
    // 作業用のパッケージは target/atcoder-studio-check に書く。足す条件 d：`../` の相対パスの依存は、絶対パスにして書くので読める
    #[test]
    fn builds_the_bundled_source_without_touching_the_package() {
        let temp = TempDir::new("build");
        temp.write(
            "acd_fake_dep/Cargo.toml",
            "[package]\nname = \"acd_fake_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        temp.write(
            "acd_fake_dep/src/lib.rs",
            "pub fn two() -> i32 {\n    2\n}\n",
        );
        temp.write(
            "pkg/Cargo.toml",
            "[package]\nname = \"acd_fake_main\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nacd_fake_dep = { path = \"../acd_fake_dep\" }\n\n[workspace]\n",
        );
        temp.write("pkg/src/main.rs", "fn main() {}\n");
        temp.write("pkg/Cargo.lock", "version = 4\n");
        let package_dir = temp.0.join("pkg");
        let cargo = cargo();
        let metadata = crate::toolchain::metadata_json(&cargo, &package_dir).unwrap();
        let package = crate::rust_library::package_in(&metadata, &package_dir).unwrap();
        let before: Vec<Vec<u8>> = ["Cargo.toml", "Cargo.lock", "src/main.rs"]
            .iter()
            .map(|f| hash(&package_dir.join(f)))
            .collect();
        let plan = Plan {
            package_dir: package_dir.clone(),
            edition: package.edition.clone(),
            dependencies: package.dependencies.clone(),
            lock: Some(package_dir.join("Cargo.lock")),
            libraries: None,
        };
        let source = "mod geo {\n    pub fn three() -> i32 {\n        3\n    }\n}\nfn main() {\n    println!(\"{}\", geo::three() + acd_fake_dep::two());\n}\n";
        check_build(&cargo, &plan, source).unwrap();
        let after: Vec<Vec<u8>> = ["Cargo.toml", "Cargo.lock", "src/main.rs"]
            .iter()
            .map(|f| hash(&package_dir.join(f)))
            .collect();
        assert_eq!(before, after);
        let work = package_dir.join("target").join(CHECK_DIR);
        assert_eq!(
            std::fs::read_to_string(work.join("src/main.rs")).unwrap(),
            source
        );
        assert!(
            std::fs::read_to_string(work.join("Cargo.toml"))
                .unwrap()
                .contains("\"acd_fake_dep\" = { path = \"")
        );
    }

    // AC29-08：まとめるとコンパイルできないもの（同じ名前の mod が 2 つ）は、送らずにエラーを出す。エラーの文に一時フォルダの絶対パスが残らない
    #[test]
    fn refuses_a_source_that_does_not_build() {
        let temp = TempDir::new("broken");
        temp.write(
            "pkg/Cargo.toml",
            "[package]\nname = \"acd_fake_main\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
        );
        temp.write("pkg/src/main.rs", "fn main() {}\n");
        let plan = Plan {
            package_dir: temp.0.join("pkg"),
            edition: "2024".into(),
            dependencies: Vec::new(),
            lock: None,
            libraries: None,
        };
        let error = check_build(
            &cargo(),
            &plan,
            "mod acd_fake {}\nmod acd_fake {}\nfn main() {}\n",
        )
        .unwrap_err();
        assert!(
            error.contains("ビルドが通らない") && error.contains("acd_fake"),
            "{error}"
        );
        assert!(error.contains("main.rs"), "{error}");
        let temp_plain = plain_path(&temp.0).to_ascii_lowercase();
        let lower = error.to_ascii_lowercase();
        assert!(
            !lower.contains(&temp_plain) && !lower.contains(&temp_plain.replace('/', "\\")),
            "{error}"
        );
    }

    // F13 の 6：`--offline` なので、手元にない依存は取りに行かず、送らない（偽の名前のクレート）
    #[test]
    fn refuses_without_fetching_missing_crates() {
        let temp = TempDir::new("offline");
        temp.write(
            "pkg/Cargo.toml",
            "[package]\nname = \"acd_fake_main\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
        );
        let plan = Plan {
            package_dir: temp.0.join("pkg"),
            edition: "2024".into(),
            dependencies: vec![registry("acd_fake_missing_crate", "=9.9.9")],
            lock: None,
            libraries: None,
        };
        let error = check_build(&cargo(), &plan, "fn main() {}\n").unwrap_err();
        assert!(
            error.contains("提出しません") && error.contains("サンプルテスト"),
            "{error}"
        );
    }

    // 足す条件 b：時間の上限を超えたら止めて、送らない（上限を短くして確かめる。余裕は広げない）
    #[test]
    fn stops_the_check_at_the_time_limit() {
        let temp = TempDir::new("limit");
        let plan = Plan {
            package_dir: temp.0.join("pkg"),
            edition: "2024".into(),
            dependencies: Vec::new(),
            lock: None,
            libraries: None,
        };
        let error = check_build_with(&cargo(), &plan, "fn main() {}\n", Duration::from_millis(1))
            .unwrap_err();
        assert!(
            error.contains("終わらない") && error.contains("提出しません"),
            "{error}"
        );
    }
}
