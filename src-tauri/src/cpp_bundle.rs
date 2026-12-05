// C++ のライブラリの展開（Phase 27 作業 1。D-237・D-248。Windows 版で新しく書いた。元の版のコードは写していない）
//
// - 提出と「コードをコピー」のとき、main.cpp の行の頭が `#include "…"` の行を、そのヘッダーの中身に置き換える
// - 探す順は、読む側のファイルのフォルダ → AC Library → libraries/cpp（ビルドの -I と同じ順。計画書の F10 の 2）
// - AC Library で見つかるもの・`#include <…>` は展開しない（ジャッジにある）
// - 実際のパスが、作業領域・libraries/cpp・AC Library の外なら展開しない（F10 の 4）
// - 同じヘッダーは 1 回だけ入れる（canonicalize したパスで比べる。F10 の 5）。`#pragma once` の行は消す
// - 行ごとに見るだけで、`/* … */` の中や `#if` の中かは区別しない（D-248）
// - ヘッダーの頭の BOM は外し、改行は main.cpp にそろえる（F10 の 7）
// - 目印のコメント・表示の名前に、絶対パスを入れない（提出のコードは、コンテストのあと公開されるため。足す条件 c）

use std::path::{Path, PathBuf};

// 1 つのヘッダーの大きさの上限（提出の上限と同じ。これより大きいものは、展開しても送れない）
const HEADER_LIMIT: usize = 512 * 1024;

// 探す場所と、展開してよい場所。どれも canonicalize 済みでなくてよい（bundle の中で canonicalize する）
#[derive(Debug, Clone)]
pub struct Places {
    // 作業領域のルート
    pub root: PathBuf,
    // AC Library（libraries/ac-library。この下に atcoder/ がある）。なければ None
    pub ac_library: Option<PathBuf>,
    // 自作のライブラリ（libraries/cpp）。なければ None
    pub library: Option<PathBuf>,
}

// 展開したヘッダーがどこにあったか（確認のダイアログの表示に使う）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    // main.cpp のフォルダの中
    Beside,
    // libraries/cpp の中
    Library,
    // 作業領域のほかの場所
    Workspace,
}

// 展開したヘッダー
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    // 置き場所（place）からの相対のパス。区切りは `/`（Windows でも）
    pub name: String,
    pub place: Place,
    // 実際のパス（canonicalize 済み。表示には使わない）
    pub path: PathBuf,
    // 更新時刻（UNIX 時間のミリ秒）。読めなければ None
    pub modified_ms: Option<u64>,
}

impl Header {
    // 確認のダイアログに出す名前（「segtree.hpp（libraries/cpp）」の形。フルパスは出さない）
    pub fn label(&self) -> String {
        let place = match self.place {
            Place::Beside => "main.cpp の隣",
            Place::Library => "libraries/cpp",
            Place::Workspace => "作業領域",
        };
        format!("{}（{place}）", self.name)
    }
}

// 展開しなかった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    // どこにも見つからない
    NotFound,
    // 作業領域・libraries/cpp・AC Library の外を指す（絶対パスで書いたものも）
    Outside,
    // 読めない（UTF-8 でない・大きすぎる）
    Unreadable,
}

// 展開しなかった `#include "…"`（行は残す。提出の前のチェックで注意を出す）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unexpanded {
    // `#include` に書いた名前。絶対パスで書いたものは「（絶対パス）」にする（表示に絶対パスを出さない）
    pub name: String,
    // 読んだヘッダーの表示の名前（Header::label）。main.cpp なら None
    pub from: Option<String>,
    pub problem: Problem,
}

// 展開の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    // 展開したもの（展開するものがなければ、もとの中身のまま）
    pub source: String,
    // 展開したヘッダー（初めて入れた順）
    pub headers: Vec<Header>,
    pub unexpanded: Vec<Unexpanded>,
}

impl Bundle {
    // ヘッダーを展開したか（送る前の文法の確かめをするか）
    pub fn expanded(&self) -> bool {
        !self.headers.is_empty()
    }

    // 展開したヘッダーの、いちばん新しい更新時刻（サンプルテストのあとに変わったかを見る。C-10）
    pub fn newest_header_ms(&self) -> Option<u64> {
        self.headers.iter().filter_map(|h| h.modified_ms).max()
    }
}

// 行が `#include "名前"` なら、その名前。行の頭の空白と、`#` と `include` の間の空白は許す。
// `"` のあとは見ない（コメントがあってもよい）。空の名前は None
pub fn quoted_include(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('#')?.trim_start();
    let rest = rest.strip_prefix("include")?.trim_start();
    let name = rest.strip_prefix('"')?;
    let name = &name[..name.find('"')?];
    (!name.is_empty()).then_some(name)
}

// 行が `#pragma once` か（行の頭の空白、`#` と `pragma` の間の空白、後ろのコメントは許す）
fn pragma_once(line: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix('#') else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix("pragma") else {
        return false;
    };
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let Some(rest) = rest.trim_start().strip_prefix("once") else {
        return false;
    };
    let rest = rest.trim();
    rest.is_empty() || rest.starts_with("//") || rest.starts_with("/*")
}

// `#include` に書いた名前が絶対パスか（どの OS でも、`/`・`\` で始まるもの、`C:` の形で始まるもの）
fn looks_absolute(name: &str) -> bool {
    let bytes = name.as_bytes();
    name.starts_with(['/', '\\'])
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

// main.cpp の改行（最初の改行が CRLF なら CRLF。改行がなければ LF）
fn newline_of(source: &str) -> &'static str {
    match source.find('\n') {
        Some(at) if source[..at].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

// ヘッダーを読む（UTF-8・上限まで）。頭の BOM は外す
fn read_header(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > HEADER_LIMIT {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

fn modified_ms(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let elapsed = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(elapsed.as_millis() as u64)
}

// base からの相対のパスを `/` でつなぐ
fn relative_name(path: &Path, base: &Path) -> Option<String> {
    let relative = path.strip_prefix(base).ok()?;
    Some(
        relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

// 名前を探した結果
enum Resolved {
    // 展開するヘッダー（canonicalize 済み）
    Found(PathBuf),
    // AC Library のもの（展開しない。ジャッジにある）
    AcLibrary,
    Missing(Problem),
}

// 探す場所（canonicalize 済み）と、main.cpp の改行
struct Context {
    root: Option<PathBuf>,
    ac_library: Option<PathBuf>,
    library: Option<PathBuf>,
    main_dir: PathBuf,
    newline: &'static str,
}

// 展開の途中の状態
struct State {
    // 入れたヘッダー（と main.cpp）の実際のパス
    seen: std::collections::HashSet<PathBuf>,
    headers: Vec<Header>,
    unexpanded: Vec<Unexpanded>,
    // 中身を変えたか（変えなければ、もとの中身のまま返す）
    changed: bool,
}

impl Context {
    // name を、読む側のファイルのフォルダ dir → AC Library → libraries/cpp の順に探す（g++ の `"…"` と -I の順）。
    // 最初に見つかったものが外を指していれば、ほかの場所は探さない（g++ はそれを読むので）
    fn resolve(&self, name: &str, dir: &Path) -> Resolved {
        if looks_absolute(name) {
            return Resolved::Missing(Problem::Outside);
        }
        let bases = [
            Some(dir),
            self.ac_library.as_deref(),
            self.library.as_deref(),
        ];
        for base in bases.into_iter().flatten() {
            let candidate = base.join(name);
            if !candidate.is_file() {
                continue;
            }
            let Ok(real) = candidate.canonicalize() else {
                return Resolved::Missing(Problem::Unreadable);
            };
            if self
                .ac_library
                .as_ref()
                .is_some_and(|ac| real.starts_with(ac))
            {
                return Resolved::AcLibrary;
            }
            let inside = [&self.root, &self.library]
                .into_iter()
                .flatten()
                .any(|allowed| real.starts_with(allowed));
            if !inside {
                return Resolved::Missing(Problem::Outside);
            }
            return Resolved::Found(real);
        }
        Resolved::Missing(Problem::NotFound)
    }

    // 展開したヘッダーの表示（libraries/cpp → main.cpp のフォルダ → 作業領域の順に、どこの中かを見る）
    fn header(&self, path: &Path) -> Header {
        let places = [
            (self.library.as_deref(), Place::Library),
            (Some(self.main_dir.as_path()), Place::Beside),
            (self.root.as_deref(), Place::Workspace),
        ];
        let (name, place) = places
            .into_iter()
            .find_map(|(base, place)| Some((relative_name(path, base?)?, place)))
            .unwrap_or_else(|| {
                // resolve で中だと確かめているので、ここには来ない見込み。来てもファイルの名前だけにする
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (name, Place::Workspace)
            });
        Header {
            name,
            place,
            path: path.to_path_buf(),
            modified_ms: modified_ms(path),
        }
    }

    // `#include "name"`（dir のファイルの行。from はそのファイルの表示の名前、main.cpp なら None）を展開して out に書く。
    // 行を置き換えた（展開した・もう入れたので消した）なら true。行をそのまま残すなら false
    fn include(
        &self,
        name: &str,
        dir: &Path,
        from: Option<&str>,
        state: &mut State,
        out: &mut String,
    ) -> bool {
        let unexpanded = |problem: Problem| Unexpanded {
            name: if looks_absolute(name) {
                "（絶対パス）".to_string()
            } else {
                name.to_string()
            },
            from: from.map(str::to_string),
            problem,
        };
        let path = match self.resolve(name, dir) {
            Resolved::Found(path) => path,
            Resolved::AcLibrary => return false,
            Resolved::Missing(problem) => {
                state.unexpanded.push(unexpanded(problem));
                return false;
            }
        };
        if state.seen.contains(&path) {
            state.changed = true;
            return true;
        }
        let Some(text) = read_header(&path) else {
            state.unexpanded.push(unexpanded(Problem::Unreadable));
            return false;
        };
        state.seen.insert(path.clone());
        state.changed = true;
        let header = self.header(&path);
        let label = header.label();
        state.headers.push(header);
        let newline = self.newline;
        out.push_str(&format!("// ---- 展開：{name} ----{newline}"));
        let header_dir = path.parent().unwrap_or(&path).to_path_buf();
        for line in text.lines() {
            if pragma_once(line) {
                continue;
            }
            if let Some(inner) = quoted_include(line)
                && self.include(inner, &header_dir, Some(&label), state, out)
            {
                continue;
            }
            out.push_str(line);
            out.push_str(newline);
        }
        out.push_str(&format!("// ---- ここまで：{name} ----{newline}"));
        true
    }
}

// main（main.cpp のパス）の中身 source を展開する。main.cpp の行は、置き換える行のほかは、改行も含めてそのまま残す
pub fn bundle(main: &Path, source: &str, places: &Places) -> Bundle {
    let canonical = |path: &Path| path.canonicalize().ok();
    let main_real = canonical(main).unwrap_or_else(|| main.to_path_buf());
    let context = Context {
        root: canonical(&places.root),
        ac_library: places.ac_library.as_deref().and_then(canonical),
        library: places.library.as_deref().and_then(canonical),
        main_dir: main_real.parent().unwrap_or(&main_real).to_path_buf(),
        newline: newline_of(source),
    };
    let mut state = State {
        seen: std::collections::HashSet::from([main_real.clone()]),
        headers: Vec::new(),
        unexpanded: Vec::new(),
        changed: false,
    };
    let (bom, body) = match source.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", source),
    };
    let mut out = String::with_capacity(source.len());
    out.push_str(bom);
    for piece in body.split_inclusive('\n') {
        let line = piece.trim_end_matches('\n').trim_end_matches('\r');
        let replaced = quoted_include(line).is_some_and(|name| {
            context.include(name, &context.main_dir, None, &mut state, &mut out)
        });
        if !replaced {
            out.push_str(piece);
        }
    }
    Bundle {
        source: if state.changed {
            out
        } else {
            source.to_string()
        },
        headers: state.headers,
        unexpanded: state.unexpanded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!(
                "atcoder-studio-bundle-{name}-{}",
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

    // 作業領域（ws）・アプリのフォルダの libraries/cpp と libraries/ac-library・外のフォルダ（outside）を作る。
    // 値は偽のもの。中身は g++ だけのヘッダーを使わない小さなもの（足す条件 b）
    struct Fixture {
        temp: TempDir,
        root: PathBuf,
        dir: PathBuf,
        lib: PathBuf,
        ac: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let temp = TempDir::new(name);
            for sub in [
                "ws/abc480/abc480_a",
                "app/libraries/cpp",
                "app/libraries/ac-library/atcoder",
                "outside",
            ] {
                std::fs::create_dir_all(temp.0.join(sub)).unwrap();
            }
            let root = temp.0.join("ws").canonicalize().unwrap();
            let dir = root.join("abc480/abc480_a");
            let lib = temp.0.join("app/libraries/cpp").canonicalize().unwrap();
            let ac = temp
                .0
                .join("app/libraries/ac-library")
                .canonicalize()
                .unwrap();
            Fixture {
                temp,
                root,
                dir,
                lib,
                ac,
            }
        }

        fn places(&self) -> Places {
            Places {
                root: self.root.clone(),
                ac_library: Some(self.ac.clone()),
                library: Some(self.lib.clone()),
            }
        }

        fn main(&self) -> PathBuf {
            self.dir.join("main.cpp")
        }

        // main.cpp を書いて展開する
        fn bundle(&self, source: &str) -> Bundle {
            write(&self.main(), source);
            bundle(&self.main(), source, &self.places())
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn names(bundle: &Bundle) -> Vec<String> {
        bundle.headers.iter().map(Header::label).collect()
    }

    #[test]
    fn reads_quoted_include_lines() {
        assert_eq!(quoted_include("#include \"a.hpp\""), Some("a.hpp"));
        assert_eq!(
            quoted_include("  # include  \"lib/x.hpp\" // コメント"),
            Some("lib/x.hpp")
        );
        assert_eq!(quoted_include("\t#include\"b.hpp\""), Some("b.hpp"));
        for line in [
            "#include <vector>",
            "#include_next \"a.hpp\"",
            "#include \"\"",
            "#include \"a.hpp",
            "// #include \"a.hpp\"",
            "int x; #include \"a.hpp\"",
        ] {
            assert_eq!(quoted_include(line), None, "{line}");
        }
    }

    // AC27-10：`#include "…"` のない main.cpp は、中身がそのまま（`#include <…>` も残す）
    #[test]
    fn leaves_a_source_without_quoted_includes() {
        let fixture = Fixture::new("plain");
        let source = "#include <vector>\r\n#include<atcoder/all>\nint main() { return 0; }";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert!(!bundle.expanded());
        assert!(bundle.unexpanded.is_empty());
        assert_eq!(bundle.newest_header_ms(), None);
    }

    // libraries/cpp のヘッダーを、目印のコメントで挟んで入れる。`#pragma once` の行は消す
    #[test]
    fn expands_a_library_header() {
        let fixture = Fixture::new("library");
        write(
            &fixture.lib.join("segtree.hpp"),
            "#pragma once\nstruct Seg { int n; };\n  #  pragma   once  // 2 回目\n",
        );
        let bundle = fixture
            .bundle("#include <vector>\n#include \"segtree.hpp\"\nint main() { return 0; }\n");
        assert_eq!(
            bundle.source,
            "#include <vector>\n// ---- 展開：segtree.hpp ----\nstruct Seg { int n; };\n// ---- ここまで：segtree.hpp ----\nint main() { return 0; }\n"
        );
        assert!(bundle.expanded());
        assert_eq!(names(&bundle), ["segtree.hpp（libraries/cpp）"]);
        assert_eq!(bundle.headers[0].place, Place::Library);
        assert!(bundle.headers[0].modified_ms.is_some());
        assert_eq!(bundle.newest_header_ms(), bundle.headers[0].modified_ms);
        assert!(bundle.unexpanded.is_empty());
    }

    // AC27-05：入れ子も展開し、同じヘッダーは 1 回だけ。互いに読み合っても止まる
    #[test]
    fn expands_nested_headers_once() {
        let fixture = Fixture::new("nested");
        write(&fixture.lib.join("common.hpp"), "using ll = long long;\n");
        write(
            &fixture.lib.join("graph/a.hpp"),
            "#include \"../common.hpp\"\n#include \"b.hpp\"\nll a();\n",
        );
        write(
            &fixture.lib.join("graph/b.hpp"),
            "#include \"common.hpp\"\n#include \"a.hpp\"\nll b();\n",
        );
        let bundle = fixture.bundle(
            "#include \"graph/a.hpp\"\n#include \"graph/b.hpp\"\nint main() { return 0; }\n",
        );
        assert_eq!(
            bundle.source,
            "// ---- 展開：graph/a.hpp ----\n\
             // ---- 展開：../common.hpp ----\nusing ll = long long;\n// ---- ここまで：../common.hpp ----\n\
             // ---- 展開：b.hpp ----\nll b();\n// ---- ここまで：b.hpp ----\n\
             ll a();\n// ---- ここまで：graph/a.hpp ----\n\
             int main() { return 0; }\n"
        );
        assert_eq!(
            names(&bundle),
            [
                "graph/a.hpp（libraries/cpp）",
                "common.hpp（libraries/cpp）",
                "graph/b.hpp（libraries/cpp）",
            ]
        );
        assert!(bundle.unexpanded.is_empty());
    }

    // AC27-06：main.cpp の隣のヘッダーが、libraries/cpp の同じ名前より先
    #[test]
    fn prefers_a_header_beside_main() {
        let fixture = Fixture::new("beside");
        write(&fixture.lib.join("util.hpp"), "int from_library();\n");
        write(&fixture.dir.join("util.hpp"), "int from_beside();\n");
        write(&fixture.dir.join("sub/x.hpp"), "int x();\n");
        let bundle = fixture.bundle("#include \"util.hpp\"\n#include \"sub/x.hpp\"\n");
        assert!(bundle.source.contains("from_beside"));
        assert!(!bundle.source.contains("from_library"));
        assert_eq!(
            names(&bundle),
            ["util.hpp（main.cpp の隣）", "sub/x.hpp（main.cpp の隣）"]
        );
        assert_eq!(bundle.headers[0].place, Place::Beside);
    }

    // 作業領域のほかの場所（コンテストのフォルダなど）のヘッダーも展開する
    #[test]
    fn expands_a_header_elsewhere_in_the_workspace() {
        let fixture = Fixture::new("workspace");
        write(&fixture.root.join("abc480/shared.hpp"), "int shared();\n");
        let bundle = fixture.bundle("#include \"../shared.hpp\"\n");
        assert!(bundle.source.contains("int shared();"));
        assert_eq!(names(&bundle), ["abc480/shared.hpp（作業領域）"]);
        assert_eq!(bundle.headers[0].place, Place::Workspace);
    }

    // AC27-07：ないヘッダーは、行を残して知らせる（入れ子の中のものも、どのヘッダーから読んだかと一緒に）
    #[test]
    fn keeps_a_missing_header_line() {
        let fixture = Fixture::new("missing");
        write(
            &fixture.lib.join("a.hpp"),
            "#include \"nothing.hpp\"\nint a();\n",
        );
        let bundle = fixture.bundle("#include \"none.hpp\"\n#include \"a.hpp\"\n");
        assert_eq!(
            bundle.source,
            "#include \"none.hpp\"\n// ---- 展開：a.hpp ----\n#include \"nothing.hpp\"\nint a();\n// ---- ここまで：a.hpp ----\n"
        );
        assert_eq!(
            bundle.unexpanded,
            [
                Unexpanded {
                    name: "none.hpp".into(),
                    from: None,
                    problem: Problem::NotFound,
                },
                Unexpanded {
                    name: "nothing.hpp".into(),
                    from: Some("a.hpp（libraries/cpp）".into()),
                    problem: Problem::NotFound,
                },
            ]
        );
    }

    // AC Library で見つかるものは展開しない（libraries/cpp に同じ名前があっても、AC Library が先。F10 の 2）。
    // 手元に AC Library がなければ、見つからないと知らせる（F10 の 3）
    #[test]
    fn leaves_ac_library_headers() {
        let fixture = Fixture::new("acl");
        write(
            &fixture.ac.join("atcoder/dsu.hpp"),
            "namespace atcoder {}\n",
        );
        write(&fixture.lib.join("atcoder/dsu.hpp"), "int own_dsu();\n");
        let source = "#include \"atcoder/dsu.hpp\"\nint main() { return 0; }\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert!(!bundle.expanded());
        assert!(bundle.unexpanded.is_empty());

        std::fs::remove_file(fixture.lib.join("atcoder/dsu.hpp")).unwrap();
        let places = Places {
            ac_library: None,
            ..fixture.places()
        };
        let bundle = super::bundle(&fixture.main(), source, &places);
        assert_eq!(bundle.source, source);
        assert_eq!(
            bundle.unexpanded,
            [Unexpanded {
                name: "atcoder/dsu.hpp".into(),
                from: None,
                problem: Problem::NotFound,
            }]
        );
    }

    // F10 の 4・足す条件 d：`..` で外へ出るもの・絶対パスで書いたものは展開しない
    #[test]
    fn refuses_headers_outside_by_path() {
        let fixture = Fixture::new("outside");
        write(&fixture.temp.0.join("outside/x.hpp"), "int outside();\n");
        let absolute = fixture.lib.join("abs.hpp");
        write(&absolute, "int absolute();\n");
        let absolute_line = format!("#include \"{}\"", absolute.display());
        let source = format!(
            "#include \"../../../outside/x.hpp\"\n#include \"..\\..\\..\\outside\\x.hpp\"\n{absolute_line}\n"
        );
        let bundle = fixture.bundle(&source);
        assert_eq!(bundle.source, source);
        assert!(!bundle.expanded());
        let problems: Vec<(String, Problem)> = bundle
            .unexpanded
            .iter()
            .map(|item| (item.name.clone(), item.problem))
            .collect();
        // `..\` の形は、Windows では外を指し、Unix では `\` が名前の一部なので見つからない（F10 の 6）
        #[cfg(windows)]
        let backslash = Problem::Outside;
        #[cfg(not(windows))]
        let backslash = Problem::NotFound;
        assert_eq!(
            problems,
            [
                ("../../../outside/x.hpp".to_string(), Problem::Outside),
                ("..\\..\\..\\outside\\x.hpp".to_string(), backslash),
                ("（絶対パス）".to_string(), Problem::Outside),
            ]
        );
    }

    // 足す条件 d：libraries/cpp の中のリンクが外を指すときは展開しない（Unix はシンボリックリンク、Windows はジャンクション）
    #[test]
    fn refuses_headers_outside_by_link() {
        let fixture = Fixture::new("link");
        let outside = fixture.temp.0.join("outside");
        write(&outside.join("x.hpp"), "int outside();\n");
        let link = fixture.lib.join("linked");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        #[cfg(windows)]
        let _junction = crate::win::TestJunction::new(&link, &outside);
        let source = "#include \"linked/x.hpp\"\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert_eq!(
            bundle.unexpanded,
            [Unexpanded {
                name: "linked/x.hpp".into(),
                from: None,
                problem: Problem::Outside,
            }]
        );
    }

    // 読めないヘッダー（UTF-8 でない）は、行を残して知らせる
    #[test]
    fn keeps_an_unreadable_header_line() {
        let fixture = Fixture::new("unreadable");
        std::fs::write(fixture.lib.join("bad.hpp"), [0xff, 0xfe, 0x00, b'\n']).unwrap();
        let source = "#include \"bad.hpp\"\n#include \"bad.hpp\"\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert_eq!(bundle.unexpanded.len(), 2);
        assert!(
            bundle
                .unexpanded
                .iter()
                .all(|item| item.problem == Problem::Unreadable)
        );
    }

    // F10 の 7：ヘッダーの頭の BOM は外し、改行は main.cpp（CRLF）にそろえる。main.cpp の頭の BOM は残す
    #[test]
    fn follows_the_newlines_of_main() {
        let fixture = Fixture::new("newline");
        write(
            &fixture.lib.join("bom.hpp"),
            "\u{feff}int bom();\nint lf();\r\nint end();",
        );
        let bundle = fixture.bundle("\u{feff}#include \"bom.hpp\"\r\nint main() { return 0; }\r\n");
        assert_eq!(
            bundle.source,
            "\u{feff}// ---- 展開：bom.hpp ----\r\nint bom();\r\nint lf();\r\nint end();\r\n// ---- ここまで：bom.hpp ----\r\nint main() { return 0; }\r\n"
        );
        assert_eq!(bundle.source.matches('\u{feff}').count(), 1);
        // 最後の行に改行がない main.cpp でも、展開したものの終わりに改行を入れる
        let bundle = fixture.bundle("int main() { return 0; }\n#include \"bom.hpp\"");
        assert!(bundle.source.ends_with("// ---- ここまで：bom.hpp ----\n"));
    }

    // 足す条件 c：展開したもの・目印のコメント・表示の名前に、絶対パスが入らない
    #[test]
    fn keeps_absolute_paths_out() {
        let fixture = Fixture::new("absolute");
        write(
            &fixture.lib.join("graph/d.hpp"),
            "#include \"../seg.hpp\"\nint d();\n",
        );
        write(&fixture.lib.join("seg.hpp"), "int seg();\n");
        write(&fixture.dir.join("near.hpp"), "#include \"missing.hpp\"\n");
        let absolute = format!("#include \"{}\"", fixture.lib.join("seg.hpp").display());
        let bundle = fixture.bundle(&format!(
            "#include \"graph/d.hpp\"\n#include \"near.hpp\"\n{absolute}\n"
        ));
        assert!(bundle.expanded());
        let mut shown: Vec<String> = names(&bundle);
        shown.extend(bundle.unexpanded.iter().map(|item| item.name.clone()));
        shown.extend(
            bundle
                .unexpanded
                .iter()
                .filter_map(|item| item.from.clone()),
        );
        // 名前は `/` で始まらない（Unix の絶対パスの形でない）
        for name in &shown {
            assert!(!name.starts_with(['/', '\\']), "{name:?}");
        }
        // 展開したものからは、main.cpp に書いた絶対パスの行（展開しなかったもの）を除いて見る
        let expanded = bundle.source.replace(&absolute, "");
        shown.push(expanded);
        let temp = fixture.temp.0.to_string_lossy().into_owned();
        for text in &shown {
            for bad in [temp.as_str(), ":\\", ":/", "/Users/", "\\\\?\\"] {
                assert!(!text.contains(bad), "{text:?} に {bad:?} がある");
            }
        }
        assert_eq!(
            names(&bundle),
            [
                "graph/d.hpp（libraries/cpp）",
                "seg.hpp（libraries/cpp）",
                "near.hpp（main.cpp の隣）",
            ]
        );
    }

    // Windows：大文字と小文字だけが違う名前は同じファイル（1 回だけ）。`\` の区切りでも探す（F10 の 5・6）
    #[cfg(windows)]
    #[test]
    fn treats_names_like_windows() {
        let fixture = Fixture::new("windows");
        write(&fixture.lib.join("segtree.hpp"), "int seg();\n");
        write(&fixture.lib.join("graph/d.hpp"), "int d();\n");
        let bundle = fixture.bundle(
            "#include \"SegTree.hpp\"\n#include \"segtree.hpp\"\n#include \"graph\\d.hpp\"\n",
        );
        assert_eq!(bundle.source.matches("int seg();").count(), 1);
        assert!(bundle.source.contains("// ---- 展開：SegTree.hpp ----"));
        assert!(bundle.source.contains("// ---- 展開：graph\\d.hpp ----"));
        // 表示の名前は、ディスクの上の名前で、`/` 区切り
        assert_eq!(
            names(&bundle),
            [
                "segtree.hpp（libraries/cpp）",
                "graph/d.hpp（libraries/cpp）"
            ]
        );
        assert!(bundle.unexpanded.is_empty());
    }

    // Unix（macOS）：`\` は名前の一部（今の g++ と同じ。F10 の 6）
    #[cfg(unix)]
    #[test]
    fn treats_backslash_as_a_name_on_unix() {
        let fixture = Fixture::new("unix");
        write(&fixture.lib.join("graph/d.hpp"), "int d();\n");
        let source = "#include \"graph\\d.hpp\"\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert_eq!(bundle.unexpanded[0].problem, Problem::NotFound);
    }
}
