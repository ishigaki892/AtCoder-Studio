// Rust の `mod` の展開（Phase 28 作業 1。D-249・D-250。Windows 版で新しく書いた。元の版のコードは写していない）
//
// - 提出と「コードをコピー」のとき、bin のソースの `mod x;`（別のファイルを読むモジュールの宣言）を `mod x { <中身> }` に置き換える
// - 前の属性と見え方（`pub(…)`）はそのまま残す。中身は書き換えない（頭の BOM だけ外す。改行も変えない。F12 の 3）
// - ファイルは Rust の決まりどおりに探す：bin のソースと `mod.rs` の中は同じフォルダ、ほかの `y.rs` の中は `y/`。
//   インラインのモジュール（`mod a { … }`）の中は 1 段深く。`x.rs` か `x/mod.rs`。両方あれば誤り（送らない）
// - 文字列・文字・コメントの中は数えない（Rust の字句を読む。AC28-06）
// - 見つからないもの・`#[path]` の付いたもの・パッケージのフォルダの外・読めないものは展開せず、行を残して知らせる（AC28-05）
// - 同じファイルを 2 つの `mod` で読むのは、Rust では別のモジュールなので、それぞれ展開する。リンクで輪になったときは誤り
// - 展開したファイルの中の `include!` などは知らせる（相対パスがずれる。F12 の 4）
// - 目印のコメント・表示の名前に、絶対パスを入れない（提出のコードは、コンテストのあと公開されるため。足す条件 d）

use std::path::{Path, PathBuf};

use crate::cpp_bundle::{modified_ms, newline_of, relative_name};

// 展開したモジュールのファイル
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    // パッケージのフォルダからの相対のパス（例：src/geo.rs）。区切りは `/`（Windows でも）
    pub name: String,
    // 実際のパス（canonicalize 済み。表示には使わない）
    pub path: PathBuf,
    // 更新時刻（UNIX 時間のミリ秒）。読めなければ None
    pub modified_ms: Option<u64>,
}

// 展開しなかった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    // `x.rs` も `x/mod.rs` もない
    NotFound,
    // `#[path]` の付いたもの、`#[path]` の付いたインラインのモジュールの中のもの
    PathAttribute,
    // パッケージのフォルダの外（リンク・ジャンクションの先が外）
    Outside,
    // 読めない（UTF-8 でない・大きすぎる）
    Unreadable,
}

// 展開しなかった `mod x;`（行は残す。提出の前のチェックで注意を出す）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unexpanded {
    // `mod` のあとに書いた名前（`r#match` は書いたまま）
    pub module: String,
    // 宣言のあるファイルの表示の名前（例：src/main.rs）
    pub from: String,
    pub problem: Problem,
}

// 展開の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    // 展開したもの（展開するものがなければ、もとの中身のまま）
    pub source: String,
    // 展開したファイル（初めて入れた順。親が先）
    pub modules: Vec<Module>,
    pub unexpanded: Vec<Unexpanded>,
    // 中に `include!`・`include_str!`・`include_bytes!` のある、展開したファイルの表示の名前
    pub includes: Vec<String>,
}

// 1 つのファイルの大きさの上限（提出の上限と同じ。これより大きいものは、展開しても送れない）
const FILE_LIMIT: usize = 512 * 1024;
// 入れ子の深さと、展開したあとの大きさの上限（同じファイルを何度も読む形で、大きくなりすぎないように）
const DEPTH_LIMIT: usize = 64;
const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;

// ---- 字句（文字列・文字・コメントを飛ばし、識別子と記号だけを見る） ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Ident,
    // `r#name`（キーワードとはみなさない）
    RawIdent,
    // ASCII の記号 1 つ
    Punct(u8),
    // 文字列・文字・数・ライフタイム
    Other,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

// UTF-8 の 1 文字のバイト数（頭のバイトから）
fn utf8_width(b: u8) -> usize {
    match b {
        0x00..=0x7f => 1,
        0x80..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

// at（開く引用符）から始まる文字列・文字の終わり（閉じたあと）。`\` は次の 1 バイトを飛ばす。閉じなければ終わりまで
fn quoted_end(bytes: &[u8], at: usize, quote: u8) -> usize {
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b if b == quote => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

// at（`r` の次）が `#` の並びと `"` なら raw 文字列。終わり（閉じたあと）を返す。raw 文字列でなければ None
fn raw_string_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut i = at;
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    if bytes.get(i) != Some(&b'"') {
        return None;
    }
    let hashes = i - at;
    i += 1;
    while i < bytes.len() {
        if bytes[i] == b'"'
            && bytes.len() > i + hashes
            && bytes[i + 1..=i + hashes].iter().all(|&b| b == b'#')
        {
            return Some(i + 1 + hashes);
        }
        i += 1;
    }
    Some(bytes.len())
}

// at（`/*`）から始まるブロックのコメントの終わり（入れ子も数える）
fn block_comment_end(bytes: &[u8], at: usize) -> usize {
    let mut depth = 0usize;
    let mut i = at;
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    bytes.len()
}

// at（`'`）から始まる文字（`'a'`・`'\''`）かライフタイム（`'a`）の終わり
fn char_or_lifetime_end(bytes: &[u8], at: usize) -> usize {
    let next = at + 1;
    match bytes.get(next) {
        None => bytes.len(),
        Some(b'\\') => quoted_end(bytes, at, b'\''),
        Some(&b) => {
            let after = next + utf8_width(b);
            if bytes.get(after) == Some(&b'\'') {
                return after + 1;
            }
            let mut i = next;
            while i < bytes.len() && is_ident_continue(bytes[i]) {
                i += 1;
            }
            i
        }
    }
}

// at が識別子の頭の文字のとき：接頭辞の付いた文字列・文字（b"…"・c"…"・b'…'・r"…"・r#"…"#・br・cr）、raw の識別子、識別子
fn word_end(bytes: &[u8], at: usize) -> (Kind, usize) {
    let first = bytes[at];
    let second = bytes.get(at + 1).copied();
    if matches!(first, b'b' | b'c') && second == Some(b'"') {
        return (Kind::Other, quoted_end(bytes, at + 1, b'"'));
    }
    if first == b'b' && second == Some(b'\'') {
        return (Kind::Other, quoted_end(bytes, at + 1, b'\''));
    }
    if matches!(first, b'b' | b'c')
        && second == Some(b'r')
        && let Some(end) = raw_string_end(bytes, at + 2)
    {
        return (Kind::Other, end);
    }
    if first == b'r' {
        if let Some(end) = raw_string_end(bytes, at + 1) {
            return (Kind::Other, end);
        }
        if second == Some(b'#') && bytes.get(at + 2).is_some_and(|&b| is_ident_start(b)) {
            let mut i = at + 2;
            while i < bytes.len() && is_ident_continue(bytes[i]) {
                i += 1;
            }
            return (Kind::RawIdent, i);
        }
    }
    let mut i = at;
    while i < bytes.len() && is_ident_continue(bytes[i]) {
        i += 1;
    }
    (Kind::Ident, i)
}

pub(crate) fn tokens(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    // 頭の BOM は飛ばす（識別子の文字と見ないように）
    let mut i = if source.starts_with('\u{feff}') { 3 } else { 0 };
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = block_comment_end(bytes, i);
            continue;
        }
        let (kind, end) = if b == b'"' {
            (Kind::Other, quoted_end(bytes, i, b'"'))
        } else if b == b'\'' {
            (Kind::Other, char_or_lifetime_end(bytes, i))
        } else if b.is_ascii_digit() {
            let mut j = i;
            while j < bytes.len() && is_ident_continue(bytes[j]) {
                j += 1;
            }
            (Kind::Other, j)
        } else if is_ident_start(b) {
            word_end(bytes, i)
        } else {
            (Kind::Punct(b), i + 1)
        };
        out.push(Token {
            kind,
            start: i,
            end: end.max(i + 1).min(bytes.len()),
        });
        i = end.max(i + 1);
    }
    out
}

// tokens[open]（開く記号）に対応する閉じる記号のあとの位置
pub(crate) fn after_matching(tokens: &[Token], open: usize, opener: u8, closer: u8) -> usize {
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        if token.kind == Kind::Punct(opener) {
            depth += 1;
        } else if token.kind == Kind::Punct(closer) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return i + 1;
            }
        }
    }
    tokens.len()
}

// 別のファイルを読む `mod x;` の宣言
#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    // 書いた名前（`r#match` はそのまま）
    module: String,
    // ファイルの名前に使う名前（`r#` を外したもの）
    file_name: String,
    // `;` の位置（バイト）
    semicolon: usize,
    // `#[path]` が付いている、または `#[path]` の付いたインラインのモジュールの中にある
    path_attribute: bool,
    // 外側のインラインのモジュールの名前（外から順）
    inline: Vec<String>,
}

struct Scan {
    declarations: Vec<Declaration>,
    // `include!`・`include_str!`・`include_bytes!` がある
    includes: bool,
}

fn scan(source: &str) -> Scan {
    let tokens = tokens(source);
    let text = |token: &Token| &source[token.start..token.end];
    let name_of = |token: &Token| match token.kind {
        Kind::Ident => Some((text(token).to_string(), text(token).to_string())),
        Kind::RawIdent => Some((text(token).to_string(), text(token)[2..].to_string())),
        _ => None,
    };
    let is_ident = |token: &Token, word: &str| token.kind == Kind::Ident && text(token) == word;
    let mut declarations = Vec::new();
    let mut includes = false;
    // `{` ごとの段。インラインのモジュールなら（名前、`#[path]` が付いているか）
    let mut stack: Vec<Option<(String, bool)>> = Vec::new();
    // 今の項目に `#[path]` が付いているか
    let mut path_attribute = false;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];
        match token.kind {
            Kind::Punct(b'#') => {
                let inner = tokens.get(i + 1).map(|t| t.kind) == Some(Kind::Punct(b'!'));
                let open = if inner { i + 2 } else { i + 1 };
                if tokens.get(open).map(|t| t.kind) == Some(Kind::Punct(b'[')) {
                    let end = after_matching(&tokens, open, b'[', b']');
                    let has_path = tokens[open..end].windows(2).any(|pair| {
                        is_ident(&pair[0], "path") && pair[1].kind == Kind::Punct(b'=')
                    });
                    if !inner && has_path {
                        path_attribute = true;
                    }
                    i = end;
                    continue;
                }
                path_attribute = false;
                i += 1;
            }
            Kind::Ident if is_ident(&token, "pub") => {
                i += 1;
                if tokens.get(i).map(|t| t.kind) == Some(Kind::Punct(b'(')) {
                    i = after_matching(&tokens, i, b'(', b')');
                }
            }
            Kind::Ident if is_ident(&token, "mod") => {
                let name = tokens.get(i + 1).and_then(name_of);
                let after = tokens.get(i + 2).copied();
                let in_path_module = stack.iter().flatten().any(|(_, path)| *path);
                match (name, after.map(|t| t.kind)) {
                    (Some((module, file_name)), Some(Kind::Punct(b';'))) => {
                        declarations.push(Declaration {
                            module,
                            file_name,
                            semicolon: after.map_or(0, |t| t.start),
                            path_attribute: path_attribute || in_path_module,
                            inline: stack.iter().flatten().map(|(n, _)| n.clone()).collect(),
                        });
                        i += 3;
                    }
                    (Some((_, file_name)), Some(Kind::Punct(b'{'))) => {
                        stack.push(Some((file_name, path_attribute)));
                        i += 3;
                    }
                    _ => i += 1,
                }
                path_attribute = false;
            }
            Kind::Ident
                if matches!(text(&token), "include" | "include_str" | "include_bytes")
                    && tokens.get(i + 1).map(|t| t.kind) == Some(Kind::Punct(b'!')) =>
            {
                includes = true;
                path_attribute = false;
                i += 1;
            }
            Kind::Punct(b'{') => {
                stack.push(None);
                path_attribute = false;
                i += 1;
            }
            Kind::Punct(b'}') => {
                stack.pop();
                path_attribute = false;
                i += 1;
            }
            _ => {
                path_attribute = false;
                i += 1;
            }
        }
    }
    Scan {
        declarations,
        includes,
    }
}

// ---- 展開 ----

// モジュールのファイルを読む（UTF-8・上限まで）。頭の BOM は外す
pub(crate) fn read_module(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > FILE_LIMIT {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

struct Expander<'a> {
    // パッケージのフォルダ（canonicalize 済み）
    package: &'a Path,
    // main の改行（目印のコメントに使う）
    newline: &'static str,
    modules: Vec<Module>,
    unexpanded: Vec<Unexpanded>,
    includes: Vec<String>,
    // 今たどっている途中のファイル（canonicalize 済み。輪を見つける）
    chain: Vec<PathBuf>,
    // 展開したあとの大きさの見込み
    size: usize,
}

impl Expander<'_> {
    // 表示の名前（パッケージのフォルダからの `/` 区切りの相対のパス。外ならファイルの名前だけ）
    fn display(&self, path: &Path) -> String {
        let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        relative_name(&real, self.package).unwrap_or_else(|| {
            real.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
    }

    // text（from のファイルの中身）の `mod x;` を展開する。child_dir は、そのファイルの `mod x;` を探すフォルダ。
    // 変えなければ None
    fn expand(
        &mut self,
        text: &str,
        from: &str,
        child_dir: &Path,
    ) -> Result<Option<String>, String> {
        let scan = scan(text);
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        let mut changed = false;
        for declaration in &scan.declarations {
            let Some(block) = self.module(declaration, from, child_dir)? else {
                continue;
            };
            out.push_str(&text[last..declaration.semicolon]);
            out.push_str(&block);
            last = declaration.semicolon + 1;
            changed = true;
        }
        if !changed {
            return Ok(None);
        }
        out.push_str(&text[last..]);
        Ok(Some(out))
    }

    // 展開しない宣言を unexpanded に足す（行はそのまま残る）。いつも None を返す
    fn skip(&mut self, declaration: &Declaration, from: &str, problem: Problem) -> Option<String> {
        self.unexpanded.push(Unexpanded {
            module: declaration.module.clone(),
            from: from.to_string(),
            problem,
        });
        None
    }

    // 1 つの宣言を `{ … }` にしたもの（`;` と置き換える）。展開しないなら None（unexpanded に足す）
    fn module(
        &mut self,
        declaration: &Declaration,
        from: &str,
        child_dir: &Path,
    ) -> Result<Option<String>, String> {
        if declaration.path_attribute {
            return Ok(self.skip(declaration, from, Problem::PathAttribute));
        }
        let dir = declaration
            .inline
            .iter()
            .fold(child_dir.to_path_buf(), |dir, name| dir.join(name));
        let file = dir.join(format!("{}.rs", declaration.file_name));
        let mod_rs = dir.join(&declaration.file_name).join("mod.rs");
        let path = match (file.is_file(), mod_rs.is_file()) {
            (true, true) => {
                return Err(format!(
                    "モジュール「{}」（{from} の中）のファイルが「{}」と「{}」の両方にあるので、どちらを読むか決められません",
                    declaration.module,
                    self.display(&file),
                    self.display(&mod_rs)
                ));
            }
            (true, false) => file,
            (false, true) => mod_rs,
            (false, false) => return Ok(self.skip(declaration, from, Problem::NotFound)),
        };
        let Ok(real) = path.canonicalize() else {
            return Ok(self.skip(declaration, from, Problem::Unreadable));
        };
        if !real.starts_with(self.package) {
            return Ok(self.skip(declaration, from, Problem::Outside));
        }
        if self.chain.contains(&real) {
            return Err(format!(
                "モジュール「{}」（{from} の中）が、リンクで輪になっているので、展開できません",
                declaration.module
            ));
        }
        if self.chain.len() >= DEPTH_LIMIT {
            return Err(format!(
                "モジュールの入れ子が深すぎるので（{DEPTH_LIMIT} 段まで）、展開できません"
            ));
        }
        let Some(content) = read_module(&real) else {
            return Ok(self.skip(declaration, from, Problem::Unreadable));
        };
        let name = self.display(&real);
        self.modules.push(Module {
            name: name.clone(),
            path: real.clone(),
            modified_ms: modified_ms(&real),
        });
        if scan(&content).includes {
            self.includes.push(name.clone());
        }
        // `x.rs` と `x/mod.rs` のどちらでも、中の `mod y;` は x/ の中を探す
        let inner_dir = dir.join(&declaration.file_name);
        self.chain.push(real);
        let body = self.expand(&content, &name, &inner_dir)?;
        self.chain.pop();
        let body = body.unwrap_or(content);
        let newline = self.newline;
        let mut block = format!(" {{{newline}// ---- 展開：{name} ----{newline}");
        block.push_str(&body);
        if !body.is_empty() && !body.ends_with('\n') {
            block.push_str(newline);
        }
        block.push_str(&format!("// ---- ここまで：{name} ----{newline}}}"));
        self.size += block.len();
        if self.size > OUTPUT_LIMIT {
            return Err("モジュールを展開したものが大きすぎるので、展開できません".to_string());
        }
        Ok(Some(block))
    }
}

// main（bin のソースのパス）の中身 source の `mod x;` を展開する。package はパッケージのフォルダ（この中のファイルだけを展開する）。
// `x.rs` と `x/mod.rs` の両方がある・リンクで輪になるときは Err（送らない・コピーもしない）
pub fn bundle(main: &Path, source: &str, package: &Path) -> Result<Bundle, String> {
    let package = package
        .canonicalize()
        .unwrap_or_else(|_| package.to_path_buf());
    let main_real = main.canonicalize().unwrap_or_else(|_| main.to_path_buf());
    let mut expander = Expander {
        package: &package,
        newline: newline_of(source),
        modules: Vec::new(),
        unexpanded: Vec::new(),
        includes: Vec::new(),
        chain: vec![main_real.clone()],
        size: source.len(),
    };
    let from = expander.display(&main_real);
    // bin のソース（クレートの根）の中の `mod x;` は、同じフォルダを探す
    let child_dir = main_real.parent().unwrap_or(&main_real).to_path_buf();
    let expanded = expander.expand(source, &from, &child_dir)?;
    Ok(Bundle {
        source: expanded.unwrap_or_else(|| source.to_string()),
        modules: expander.modules,
        unexpanded: expander.unexpanded,
        includes: expander.includes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!(
                "atcoder-studio-rsbundle-{name}-{}",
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

    // パッケージ（pkg）と、その外のフォルダ（outside）を作る。中身は std だけの小さな偽のもの
    struct Fixture {
        temp: TempDir,
        pkg: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let temp = TempDir::new(name);
            std::fs::create_dir_all(temp.0.join("pkg/src")).unwrap();
            std::fs::create_dir_all(temp.0.join("outside")).unwrap();
            let pkg = temp.0.join("pkg").canonicalize().unwrap();
            Fixture { temp, pkg }
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.pkg.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        // relative（bin のソース）に source を書いて展開する
        fn bundle_at(&self, relative: &str, source: &str) -> Result<Bundle, String> {
            self.write(relative, source);
            bundle(&self.pkg.join(relative), source, &self.pkg)
        }

        fn bundle(&self, source: &str) -> Bundle {
            self.bundle_at("src/main.rs", source).unwrap()
        }
    }

    fn names(bundle: &Bundle) -> Vec<&str> {
        bundle.modules.iter().map(|m| m.name.as_str()).collect()
    }

    // 足す条件 d：中身・表示の名前・注意に、絶対パス（ドライブ文字・`\\?\`・テストの一時フォルダ）が入らない
    fn assert_no_absolute_path(fixture: &Fixture, bundle: &Bundle) {
        let temp = fixture.temp.0.to_string_lossy().into_owned();
        let pkg = fixture.pkg.to_string_lossy().into_owned();
        for text in [&bundle.source]
            .into_iter()
            .chain(bundle.modules.iter().map(|m| &m.name))
            .chain(bundle.unexpanded.iter().map(|u| &u.from))
            .chain(bundle.includes.iter())
        {
            assert!(!text.contains(&temp) && !text.contains(&pkg), "{text}");
            assert!(!text.contains(":\\") && !text.contains(":/"), "{text}");
            assert!(!text.contains("\\\\?\\"), "{text}");
        }
        for name in names(bundle) {
            assert!(!name.starts_with('/') && !name.contains('\\'), "{name}");
        }
    }

    // AC28-01・02：`mod geo;` を `mod geo { … }` に置き換える。属性と見え方は残り、目印のコメントが入る
    #[test]
    fn expands_a_module_file() {
        let fixture = Fixture::new("file");
        fixture.write("src/geo.rs", "pub fn area() -> i64 {\n    1\n}\n");
        let bundle =
            fixture.bundle("use std::io;\n#[allow(dead_code)]\npub mod geo;\nfn main() {}\n");
        assert_eq!(
            bundle.source,
            "use std::io;\n#[allow(dead_code)]\npub mod geo {\n// ---- 展開：src/geo.rs ----\npub fn area() -> i64 {\n    1\n}\n// ---- ここまで：src/geo.rs ----\n}\nfn main() {}\n"
        );
        assert_eq!(names(&bundle), ["src/geo.rs"]);
        assert!(bundle.modules[0].modified_ms.is_some());
        assert_eq!(
            bundle.modules[0].path,
            fixture.pkg.join("src/geo.rs").canonicalize().unwrap()
        );
        assert!(bundle.unexpanded.is_empty() && bundle.includes.is_empty());
        assert_no_absolute_path(&fixture, &bundle);
    }

    // AC28-04：`geo/mod.rs` の形でも展開する。mod.rs の中の `mod point;` は同じフォルダの point.rs
    #[test]
    fn expands_the_mod_rs_form() {
        let fixture = Fixture::new("modrs");
        fixture.write("src/geo/mod.rs", "pub mod point;\n");
        fixture.write("src/geo/point.rs", "pub struct P;\n");
        let bundle = fixture.bundle("mod geo;\n");
        assert_eq!(
            bundle.source,
            "mod geo {\n// ---- 展開：src/geo/mod.rs ----\npub mod point {\n// ---- 展開：src/geo/point.rs ----\npub struct P;\n// ---- ここまで：src/geo/point.rs ----\n}\n// ---- ここまで：src/geo/mod.rs ----\n}\n"
        );
        assert_eq!(names(&bundle), ["src/geo/mod.rs", "src/geo/point.rs"]);
        assert_no_absolute_path(&fixture, &bundle);
    }

    // AC28-04：geo.rs の中の `mod point;` は geo/point.rs
    #[test]
    fn expands_a_child_of_a_module_file() {
        let fixture = Fixture::new("child");
        fixture.write("src/geo.rs", "pub mod point;\n");
        fixture.write("src/geo/point.rs", "pub struct P;\n");
        // 同じ名前でも、パッケージの直下の point.rs は読まない
        fixture.write("src/point.rs", "compile_error!(\"wrong\");\n");
        let bundle = fixture.bundle("mod geo;\n");
        assert_eq!(names(&bundle), ["src/geo.rs", "src/geo/point.rs"]);
        assert!(!bundle.source.contains("wrong"));
    }

    // AC28-04・足す条件 b：`geo.rs` と `geo/mod.rs` の両方があれば誤り（どちらを読むか決められない）
    #[test]
    fn refuses_when_both_forms_exist() {
        let fixture = Fixture::new("both");
        fixture.write("src/geo.rs", "pub fn a() {}\n");
        fixture.write("src/geo/mod.rs", "pub fn b() {}\n");
        let error = fixture.bundle_at("src/main.rs", "mod geo;\n").unwrap_err();
        assert!(
            error.contains("src/geo.rs") && error.contains("src/geo/mod.rs"),
            "{error}"
        );
        assert!(!error.contains(&*fixture.pkg.to_string_lossy()), "{error}");
        // 入れ子の中で両方あっても誤り
        let fixture = Fixture::new("both-nested");
        fixture.write("src/geo.rs", "mod point;\n");
        fixture.write("src/geo/point.rs", "\n");
        fixture.write("src/geo/point/mod.rs", "\n");
        let error = fixture.bundle_at("src/main.rs", "mod geo;\n").unwrap_err();
        assert!(error.contains("src/geo/point.rs") && error.contains("src/geo/point/mod.rs"));
    }

    // AC28-03：src/bin/a.rs → src/bin/util.rs（`pub mod math;`）→ src/bin/util/math.rs の入れ子
    #[test]
    fn expands_nested_modules_of_a_bin() {
        let fixture = Fixture::new("bin");
        fixture.write("src/bin/util.rs", "pub mod math;\n");
        fixture.write("src/bin/util/math.rs", "pub fn one() -> i32 {\n    1\n}\n");
        let bundle = fixture
            .bundle_at(
                "src/bin/a.rs",
                "mod util;\nfn main() {\n    println!(\"{}\", util::math::one());\n}\n",
            )
            .unwrap();
        assert_eq!(names(&bundle), ["src/bin/util.rs", "src/bin/util/math.rs"]);
        assert!(bundle.source.starts_with(
            "mod util {\n// ---- 展開：src/bin/util.rs ----\npub mod math {\n// ---- 展開：src/bin/util/math.rs ----\n"
        ));
        assert_no_absolute_path(&fixture, &bundle);
    }

    // インラインのモジュールの中の `mod b;` は 1 段深く探す（main の中も、geo.rs の中も）
    #[test]
    fn looks_one_level_deeper_inside_inline_modules() {
        let fixture = Fixture::new("inline");
        fixture.write("src/a/b.rs", "pub fn b() {}\n");
        fixture.write("src/geo.rs", "mod inner {\n    mod deep;\n}\n");
        fixture.write("src/geo/inner/deep.rs", "fn d() {}\n");
        let bundle = fixture.bundle(
            "mod a {\n    pub mod b;\n    fn f() {\n        let _ = 1;\n    }\n}\nmod geo;\nfn main() {}\n",
        );
        assert_eq!(
            names(&bundle),
            ["src/a/b.rs", "src/geo.rs", "src/geo/inner/deep.rs"]
        );
        assert!(bundle.unexpanded.is_empty(), "{:?}", bundle.unexpanded);
    }

    // AC28-06：文字列・文字・コメントの中の `mod x;` は数えない（ファイルがあっても展開しない）
    #[test]
    fn ignores_mod_in_strings_and_comments() {
        let fixture = Fixture::new("lexer");
        for name in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"] {
            fixture.write(&format!("src/{name}.rs"), "compile_error!(\"wrong\");\n");
        }
        for name in ["real", "real2", "real3", "real4"] {
            fixture.write(&format!("src/{name}.rs"), "\n");
        }
        let source = concat!(
            "//! mod a;\n",
            "// mod b;\n",
            "/* outer /* mod c; */ mod d; */\n",
            "const S: &str = \"mod e; \\\" mod f;\";\n",
            "const R: &str = r##\"mod g; \"# mod h;\"##;\n",
            "const B: &[u8] = b\"mod i;\";\n",
            "const Q: char = '\"'; mod real;\n",
            "const Y: u8 = b'\"'; const T: &str = \"\\\\\"; mod real2;\n",
            "fn f<'a>(x: &'a str) -> &'a str {\n    let r#mod = 1;\n    let _ = r#mod;\n    x\n}\n",
            "mod real3;\n",
            "/// mod j;\n",
            "const C: &core::ffi::CStr = c\"mod k;\"; mod real4;\n",
            "fn main() {}\n",
        );
        let bundle = fixture.bundle(source);
        assert_eq!(
            names(&bundle),
            [
                "src/real.rs",
                "src/real2.rs",
                "src/real3.rs",
                "src/real4.rs"
            ]
        );
        assert!(!bundle.source.contains("wrong"));
        assert!(bundle.unexpanded.is_empty(), "{:?}", bundle.unexpanded);
    }

    // AC28-05：見つからないもの・`#[path]` の付いたもの（cfg_attr の中も）・`#[path]` のインラインのモジュールの中は展開しない
    #[test]
    fn keeps_unexpandable_declarations() {
        let fixture = Fixture::new("unexpandable");
        for file in ["src/x.rs", "src/y.rs", "src/p/q.rs", "src/q.rs"] {
            fixture.write(file, "compile_error!(\"wrong\");\n");
        }
        let source = "mod nothing;\n#[path = \"x.rs\"]\nmod x;\n#[cfg_attr(test, path = \"y.rs\")]\npub mod y;\n#[path = \"p\"]\nmod p {\n    mod q;\n}\nfn main() {}\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert!(bundle.modules.is_empty());
        let main = "src/main.rs".to_string();
        assert_eq!(
            bundle.unexpanded,
            [
                Unexpanded {
                    module: "nothing".into(),
                    from: main.clone(),
                    problem: Problem::NotFound
                },
                Unexpanded {
                    module: "x".into(),
                    from: main.clone(),
                    problem: Problem::PathAttribute
                },
                Unexpanded {
                    module: "y".into(),
                    from: main.clone(),
                    problem: Problem::PathAttribute
                },
                Unexpanded {
                    module: "q".into(),
                    from: main,
                    problem: Problem::PathAttribute
                },
            ]
        );
        // 展開したファイルの中の見つからないものは、そのファイルの名前で知らせる
        let fixture = Fixture::new("unexpandable-nested");
        fixture.write("src/geo.rs", "mod gone;\n");
        let bundle = fixture.bundle("mod geo;\n");
        assert_eq!(
            bundle.unexpanded,
            [Unexpanded {
                module: "gone".into(),
                from: "src/geo.rs".into(),
                problem: Problem::NotFound
            }]
        );
        assert!(bundle.source.contains("mod gone;"));
    }

    // F12 の 2：`#[cfg(test)] mod tests;` もほかと同じ（あれば展開して属性は残る、なければ見つからない）
    #[test]
    fn treats_test_modules_like_others() {
        let fixture = Fixture::new("cfgtest");
        let source = "fn main() {}\n#[cfg(test)]\nmod tests;\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert_eq!(bundle.unexpanded.len(), 1);
        assert_eq!(bundle.unexpanded[0].problem, Problem::NotFound);
        fixture.write("src/tests.rs", "#[test]\nfn t() {}\n");
        let bundle = fixture.bundle(source);
        assert!(
            bundle
                .source
                .contains("#[cfg(test)]\nmod tests {\n// ---- 展開：src/tests.rs ----\n#[test]\n")
        );
        assert!(bundle.unexpanded.is_empty());
    }

    // AC28-08：`mod x;` のないソースは、そのまま（インラインのモジュールだけのものも）
    #[test]
    fn leaves_a_source_without_module_files() {
        let fixture = Fixture::new("plain");
        let source = "mod a {\n    pub fn f() {}\n}\nfn main() {\n    a::f();\n}\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert!(bundle.modules.is_empty() && bundle.unexpanded.is_empty());
        assert!(bundle.includes.is_empty());
    }

    // `mod r#match;` は match.rs を読む（書いた名前はそのまま残る）
    #[test]
    fn reads_a_raw_identifier_module() {
        let fixture = Fixture::new("raw");
        fixture.write("src/match.rs", "pub fn m() {}\n");
        let bundle = fixture.bundle("mod r#match;\n");
        assert!(
            bundle
                .source
                .starts_with("mod r#match {\n// ---- 展開：src/match.rs ----\n")
        );
        assert_eq!(names(&bundle), ["src/match.rs"]);
    }

    // 読めないファイル（UTF-8 でない）は展開しない
    #[test]
    fn keeps_an_unreadable_module() {
        let fixture = Fixture::new("unreadable");
        std::fs::write(fixture.pkg.join("src/bad.rs"), [0xff, 0xfe, 0x00, b'\n']).unwrap();
        let bundle = fixture.bundle("mod bad;\n");
        assert_eq!(bundle.source, "mod bad;\n");
        assert_eq!(bundle.unexpanded[0].problem, Problem::Unreadable);
    }

    // F12 の 3：中身の改行と文字列の中の改行は変えない。頭の BOM は外す。目印のコメントの改行は main にそろえる。main の BOM は残る
    #[test]
    fn keeps_newlines_and_strips_the_module_bom() {
        let fixture = Fixture::new("newline");
        fixture.write(
            "src/geo.rs",
            "\u{feff}pub fn g() {}\nconst S: &str = \"a\r\nb\";\r\n",
        );
        let bundle = fixture.bundle("mod geo;\r\nfn main() {}\r\n");
        assert_eq!(
            bundle.source,
            "mod geo {\r\n// ---- 展開：src/geo.rs ----\r\npub fn g() {}\nconst S: &str = \"a\r\nb\";\r\n// ---- ここまで：src/geo.rs ----\r\n}\r\nfn main() {}\r\n"
        );
        // 終わりに改行のない中身にも、改行を足してから目印のコメントを書く
        fixture.write("src/geo.rs", "pub fn g() {} // end");
        let bundle = fixture.bundle("\u{feff}mod geo;\n");
        assert_eq!(
            bundle.source,
            "\u{feff}mod geo {\n// ---- 展開：src/geo.rs ----\npub fn g() {} // end\n// ---- ここまで：src/geo.rs ----\n}\n"
        );
    }

    // F12 の 4：展開したファイルの中の include! などは知らせる（main の中のものは知らせない）
    #[test]
    fn lists_include_macros_in_expanded_files() {
        let fixture = Fixture::new("include");
        fixture.write(
            "src/geo.rs",
            "pub const T: &str = include_str!(\"t.txt\");\n// include!(\"x.rs\");\n",
        );
        fixture.write("src/plain.rs", "pub const P: &str = \"include_bytes!\";\n");
        let bundle =
            fixture.bundle("const M: &str = include_str!(\"m.txt\");\nmod geo;\nmod plain;\n");
        assert_eq!(bundle.includes, ["src/geo.rs"]);
    }

    // パッケージのフォルダの外を指すリンク（Unix はシンボリックリンク、Windows はジャンクション）は展開しない
    #[test]
    fn refuses_modules_outside_by_link() {
        let fixture = Fixture::new("link");
        let outside = fixture.temp.0.join("outside");
        std::fs::write(outside.join("mod.rs"), "pub fn outside() {}\n").unwrap();
        let link = fixture.pkg.join("src/linked");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        #[cfg(windows)]
        let _junction = crate::win::TestJunction::new(&link, &outside);
        let source = "mod linked;\nfn main() {}\n";
        let bundle = fixture.bundle(source);
        assert_eq!(bundle.source, source);
        assert_eq!(
            bundle.unexpanded,
            [Unexpanded {
                module: "linked".into(),
                from: "src/main.rs".into(),
                problem: Problem::Outside
            }]
        );
        assert_no_absolute_path(&fixture, &bundle);
    }

    // リンクで輪になる（src/a/x がパッケージの src を指す）ときは、誤りとして止める
    #[test]
    fn refuses_a_cycle_through_a_link() {
        let fixture = Fixture::new("cycle");
        fixture.write("src/a.rs", "mod x;\n");
        fixture.write("src/mod.rs", "mod a;\n");
        std::fs::create_dir_all(fixture.pkg.join("src/a")).unwrap();
        let link = fixture.pkg.join("src/a/x");
        let src = fixture.pkg.join("src");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&src, &link).unwrap();
        #[cfg(windows)]
        let _junction = crate::win::TestJunction::new(&link, &src);
        let error = fixture.bundle_at("src/main.rs", "mod a;\n").unwrap_err();
        assert!(error.contains("輪"), "{error}");
        assert!(!error.contains(&*fixture.pkg.to_string_lossy()), "{error}");
    }

    // F12 の 7：大文字と小文字だけが違う名前は、Windows では見つかるので展開する。表示の名前は実際のファイルの名前
    #[cfg(windows)]
    #[test]
    fn expands_a_name_differing_only_in_case_on_windows() {
        let fixture = Fixture::new("case");
        fixture.write("src/geo.rs", "pub fn g() {}\n");
        let bundle = fixture.bundle("mod Geo;\n");
        assert_eq!(names(&bundle), ["src/geo.rs"]);
        assert!(
            bundle
                .source
                .starts_with("mod Geo {\n// ---- 展開：src/geo.rs ----\n")
        );
        assert_no_absolute_path(&fixture, &bundle);
    }

    // AC28-02・足す条件 c：展開したものが、手元の rustc で `--edition 2024` でコンパイルでき、動く。
    // モジュールのファイルのないフォルダで、1 つのファイルだけをコンパイルする（出力はテストの一時フォルダの中だけ）。
    // rustc は cargo と同じ場所のもの。見つからなければ、飛ばさずに落とす（cargo test は cargo から動くので、ふつうはある）
    #[test]
    fn compiles_the_bundled_source_with_local_rustc() {
        let fixture = Fixture::new("rustc");
        fixture.write(
            "src/geo/mod.rs",
            "pub mod point;\npub fn one() -> i32 {\n    1\n}\n",
        );
        fixture.write(
            "src/geo/point.rs",
            "pub fn twice(x: i32) -> i32 {\n    x * 2\n}\n",
        );
        fixture.write("src/util.rs", "pub fn three() -> i32 {\n    3\n}\n");
        let bundle = fixture.bundle(
            "mod geo;\nmod util;\nfn main() {\n    println!(\"{}\", geo::point::twice(geo::one()) + util::three());\n}\n",
        );
        assert_eq!(bundle.modules.len(), 3);
        let out = fixture.temp.0.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("main.rs"), &bundle.source).unwrap();
        let cargo = crate::toolchain::find_cargo()
            .expect("cargo が見つからないので、rustc でのコンパイルを確かめられない");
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
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let run = crate::process::command(&program).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "5");
    }
}
