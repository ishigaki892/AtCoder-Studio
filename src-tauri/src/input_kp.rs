// 作った kp の入力のコードと、ファイル先頭の設定（mod・@precision・@eps）を main.kp に書く（Phase 51。D-287）
//
// - 入力のコードは `read` の行だけで、目印のコメントは付けない（ユーザーの希望）。次の順に場所を決める
//   1. 前の版が付けた目印（BEGIN・END）があれば、目印ごと置き換える
//   2. `fn main() {`・`testcases {` があれば、その中の read をすべて置き換える（なければ先頭に入れる。{ } の中の read は
//      変えない）。空行・コメント・ほかの文を挟んでいてもよい
//   3. 最上位の `read` の行（雛形の仮の入力）を、囲んだものに置き換える
//   4. 先頭の設定とコメントの後に、囲んだものを入れる
// - `read` は、テストケースが 1 つなら `fn main() { }`、複数なら `testcases { }` の中に書く（D-289。ケースの数 T は
//   kp が自動で読むので、read は書かない）。2 で、もう片方の囲みしかなければ、見出しの行を書き換える
// - `fn main` があると、最上位に実行文（print など）を書けない（kpc の S0004）。最上位に実行文があるときは、
//   テストケースが 1 つなら囲まずに read だけを書く
// - 法は、問題文の「制約」以外の区画に決まった値が 1 種類だけあるときに書く。誤差は problem.rs の
//   output_tolerance（compare.json と同じ読み方）
use std::sync::OnceLock;

use dom_query::Document;
use regex::Regex;

use crate::input_cpp::{BEGIN, END, Filled};
use crate::problem;

const INDENT: &str = "    ";
// 誤差のある問題の、小数点以下の桁数
const PRECISION: u32 = 15;

const MAIN: &str = "fn main() {";
const TESTCASES: &str = "testcases {";

// 囲みの見出し（テストケースが複数なら testcases）
fn block_header(cases: bool) -> &'static str {
    if cases { TESTCASES } else { MAIN }
}

fn block(header: &str, lines: &[String]) -> String {
    format!(
        "{header}\n{INDENT}{}\n{INDENT}\n}}",
        lines.join(&format!("\n{INDENT}"))
    )
}

// 最上位の行の（始まり, 行）。ブロックコメント（入れ子も。E-13）と三重引用符の文字列の中の行は含まない
fn top_lines(text: &str) -> Vec<(usize, &str)> {
    let hidden = hidden_ranges(text);
    let mut found = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if !line.starts_with([' ', '\t'])
            && !line.trim().is_empty()
            && !hidden.iter().any(|(start, end)| *start < at && at < *end)
        {
            found.push((at, line.trim_end()));
        }
        at += line.len();
    }
    found
}

// コメントと、文字列・文字の中身を空白にしたもの（長さと改行は同じ）。かっこの対応を数えるのに使う
pub(crate) fn mask(text: &str) -> String {
    let mut masked = text.as_bytes().to_vec();
    for (start, end) in hidden_ranges(text) {
        for byte in &mut masked[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(masked).unwrap_or_else(|_| text.to_string())
}

// コメント・文字列・文字の範囲
fn hidden_ranges(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        let len = if rest.starts_with(b"//") {
            rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
        } else if rest.starts_with(b"/*") {
            // 入れ子にできる
            let mut depth = 0;
            let mut n = 0;
            while n < rest.len() {
                if rest[n..].starts_with(b"/*") {
                    depth += 1;
                    n += 2;
                } else if rest[n..].starts_with(b"*/") {
                    depth -= 1;
                    n += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    n += 1;
                }
            }
            n
        } else if rest.starts_with(b"\"\"\"") {
            text[i + 3..].find("\"\"\"").map_or(rest.len(), |n| n + 6)
        } else if rest[0] == b'"' {
            let mut n = 1;
            while n < rest.len() && rest[n] != b'"' && rest[n] != b'\n' {
                n += if rest[n] == b'\\' { 2 } else { 1 };
            }
            (n + 1).min(rest.len())
        } else if rest[0] == b'\'' {
            // 1 文字（'{'・'\n'）だけ。ほかの ' はそのまま
            let mut chars = text[i + 1..].char_indices();
            if chars.next().is_some_and(|(_, c)| c == '\\') {
                chars.next();
            }
            match chars.next() {
                Some((n, '\'')) => n + 2,
                _ => 0,
            }
        } else {
            0
        };
        if len > 0 {
            ranges.push((i, i + len));
        }
        i += len.max(1);
    }
    ranges
}

// 形を決められないので、書き換えない（範囲の終わりが分からない、1 行に read とほかの文があるなど）
struct Unclear;

// 囲み（`fn main() {`・`testcases {`）の範囲
struct Block {
    // 見出しの始まり
    start: usize,
    // { の次
    open: usize,
    // 対応する } の位置
    close: usize,
}

// 最上位の囲み。`testcases(n) {`・`fn main() -> int {`・次の行の { も含む。なければ None
fn find_block(masked: &str, cases: bool) -> Result<Option<Block>, Unclear> {
    static PATTERNS: OnceLock<[Regex; 4]> = OnceLock::new();
    let [main, main_open, testcases, testcases_open] = PATTERNS.get_or_init(|| {
        [
            r"(?m)^fn\s+main\b",
            r"^fn\s+main\s*\(\s*\)[^{};]*\{",
            r"(?m)^testcases\b\s*[({]",
            r"^testcases\b[^{};]*\{",
        ]
        .map(|pattern| Regex::new(pattern).unwrap())
    });
    let (name, header) = if cases {
        (testcases, testcases_open)
    } else {
        (main, main_open)
    };
    let Some(found) = name.find(masked) else {
        return Ok(None);
    };
    let start = found.start();
    let open = start + header.find(&masked[start..]).ok_or(Unclear)?.end();
    let mut depth = 1;
    for (n, byte) in masked[open..].bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Ok(Some(Block {
                start,
                open,
                close: open + n,
            }));
        }
    }
    Err(Unclear)
}

// 見出しの行に本体があれば（`fn main() { solve() }`・`fn main() {}`）、改行で分ける。分けるものがなければ None
fn split_header(text: &str, masked: &str, block: &Block) -> Option<String> {
    let line_end = masked[block.open..]
        .find('\n')
        .map_or(masked.len(), |n| block.open + n);
    let (before, after) = text.split_at(block.open);
    if block.close < line_end {
        let body = text[block.open..block.close].trim();
        let body = if body.is_empty() {
            String::new()
        } else {
            format!("{INDENT}{body}\n")
        };
        return Some(format!("{before}\n{body}{}", &text[block.close..]));
    }
    (!masked[block.open..line_end].trim().is_empty())
        .then(|| format!("{before}\n{INDENT}{}", after.trim_start()))
}

// 最上位に、`fn main` と一緒に書けない（か、main の中の変数を使っているかもしれない）行があるか。
// except は、これから置き換える範囲
fn has_top_statements(text: &str, except: &[(usize, usize)]) -> bool {
    const DEFINITIONS: &[&str] = &[
        "fn ", "memo ", "memo[", "struct ", "enum ", "impl ", "const ", "mod ", "sample ",
        "sample\"", "gen ", "gen{", "brute ", "brute{", "@", "//", "/*", "*/", "\"\"\"", "}", ")",
        "]",
    ];
    top_lines(text).into_iter().any(|(at, line)| {
        !except
            .iter()
            .any(|(start, end)| (*start..*end).contains(&at))
            && !DEFINITIONS.iter().any(|start| line.starts_with(start))
    })
}

// 目印の範囲（始まり, 終わり, 行頭の空白）
fn marked(text: &str) -> Option<(usize, usize, String)> {
    let begin = text.find(BEGIN)?;
    let end = begin + text[begin..].find(END)? + END.len();
    let line = text[..begin].rfind('\n').map_or(0, |n| n + 1);
    let indent = &text[line..begin];
    indent
        .trim()
        .is_empty()
        .then(|| (begin, end, indent.to_string()))
}

// from（行の始まり）から to までの、かっこの中でない `read` の文の範囲（行の始まり〜行の終わり。終わりの改行は
// 含まない）。間に空行・コメント・ほかの文があってもよい。「,」で次の行に続く文は、続きも含める。
// 繰り返しなどの { } の中の read は、含まない
fn read_ranges(masked: &str, from: usize, to: usize) -> Result<Vec<(usize, usize)>, Unclear> {
    static READ: OnceLock<Regex> = OnceLock::new();
    let read = READ.get_or_init(|| Regex::new(r"^\s*read\s+[\p{L}_]").unwrap());
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut depth = 0i64;
    let mut continues = false;
    let mut at = from;
    for line in masked[from..to].split_inclusive('\n') {
        let end = at + line.trim_end_matches(['\n', '\r']).len();
        let starts = depth == 0 && !continues && read.is_match(line);
        for (n, byte) in line.bytes().enumerate() {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                // 1 行に、read とほかの文がある（型の `[int; n]` の ; は数えない）
                b';' if depth == 0 => {
                    let after = &line[n + 1..];
                    if read.is_match(after) || ((starts || continues) && !after.trim().is_empty()) {
                        return Err(Unclear);
                    }
                }
                _ => {}
            }
        }
        if starts {
            ranges.push((at, end));
        } else if continues && let Some(last) = ranges.last_mut() {
            last.1 = end;
        }
        // 間の空行・コメントだけの行では、続いているかを変えない
        if (starts || continues) && !line.trim().is_empty() {
            continues = depth > 0 || line.trim_end().ends_with(',');
        }
        at += line.len();
    }
    // 終わりの見つからない read
    if continues { Err(Unclear) } else { Ok(ranges) }
}

// 最初の範囲を code にし、残りの範囲は行ごと除く
fn replace_ranges(text: &str, ranges: &[(usize, usize)], code: &str) -> String {
    let mut result = String::new();
    let mut at = 0;
    for (index, (start, end)) in ranges.iter().enumerate() {
        result.push_str(&text[at..*start]);
        at = *end;
        if index == 0 {
            result.push_str(code);
        } else if let Some(n) = text[at..].find('\n') {
            at += n + 1;
        }
    }
    result.push_str(&text[at..]);
    result
}

// 設定の行（`mod 998244353`・`@eps 1e-6`）か。`mod = 7` は変数への代入なので、設定ではない
fn is_setting(line: &str) -> bool {
    line.starts_with('@')
        || line
            .strip_prefix("mod ")
            .is_some_and(|value| !value.trim_start().starts_with('='))
}

// name（mod・@precision・@eps）の設定の範囲（行末のコメントは含まない）。コメント・文字列・{ } の中の行は、設定ではない（E-12）
fn setting_range(text: &str, name: &str) -> Option<(usize, usize)> {
    let masked = mask(text);
    let mut depth = 0i64;
    let mut at = 0;
    for line in masked.split_inclusive('\n') {
        let code = line.trim();
        if depth == 0 && is_setting(code) && code.split_whitespace().next() == Some(name) {
            let start = at + line.len() - line.trim_start().len();
            return Some((start, start + code.len()));
        }
        for byte in line.bytes() {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                _ => {}
            }
        }
        at += line.len();
    }
    None
}

// 先頭の設定（mod・@…）と行コメントの終わり（続く空行は含まない）。空行の後のコメントは、次の設定がなければ
// 含めない（「定数」などの見出しなので、その前に入れる）
fn header_end(text: &str) -> usize {
    let mut end = 0;
    let mut at = 0;
    let mut gap = false;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            gap = end > 0;
        } else if is_setting(trimmed) {
            end = at;
            gap = false;
        } else if !trimmed.starts_with("//") {
            break;
        } else if !gap {
            end = at;
        }
    }
    end
}

// at（行の境目）に code を入れる。前に行があれば、blank のときは空行で区切る。後ろとは空行で区切る
fn insert_lines(text: &str, at: usize, code: &str, blank: bool) -> String {
    let (before, after) = text.split_at(at);
    let mut result = before.to_string();
    if !before.is_empty() {
        if !before.ends_with('\n') {
            result.push('\n');
        }
        if blank {
            result.push('\n');
        }
    }
    result.push_str(code);
    result.push('\n');
    if !after.is_empty() && !after.starts_with('\n') {
        result.push('\n');
    }
    result.push_str(after);
    result
}

// text に入力のコードを書いた結果。cases は、テストケースが複数の問題か。
// main や read の形を決められないときは、変えずに理由を返す（同じ入力を 2 度読むコードにしない。E-2）
pub fn fill(text: &str, solve: &[String], cases: bool) -> Filled {
    try_fill(text, solve, cases).unwrap_or_else(|Unclear| Filled {
        text: text.to_string(),
        message: "read か main() の書き方を読み取れないので、入力のコードは変えていません（read を 1 文ずつ別の行に書くと置き換えられます）"
            .to_string(),
    })
}

fn try_fill(text: &str, solve: &[String], cases: bool) -> Result<Filled, Unclear> {
    let replaced = |text: String| Filled {
        text,
        message: "入力のコードを置き換えました".to_string(),
    };
    let inserted = |text: String| Filled {
        text,
        message: "入力のコードを入れました".to_string(),
    };
    let masked = mask(text);
    let found = find_block(&masked, cases);
    // もう片方の囲みだけがあれば、見出しを書き換えてから入れる（雛形の `fn main() {` を、複数の問題でも使えるように）
    if let Ok(None) = found
        && let Some(other) = find_block(&masked, !cases)?
    {
        let (start, end) = (other.start, other.open);
        if cases
            || (text[start..end].starts_with(TESTCASES)
                && !has_top_statements(text, &[(start, end)]))
        {
            let header = block_header(cases);
            let text = format!("{}{header}{}", &text[..start], &text[end..]);
            return try_fill(&text, solve, cases);
        }
    }
    // 最上位の except の範囲に書くコード。実行文があれば、fn main では囲まない
    let whole = |except: &[(usize, usize)]| {
        if cases || !has_top_statements(text, except) {
            block(block_header(cases), solve)
        } else {
            solve.join("\n")
        }
    };
    if let Some((begin, end, indent)) = marked(text) {
        let code = if indent.is_empty() && matches!(found, Ok(None)) {
            whole(&[(begin, end)])
        } else {
            solve.join(&format!("\n{indent}"))
        };
        return Ok(replaced(format!(
            "{}{code}{}",
            &text[..begin],
            &text[end..]
        )));
    }
    if let Some(block) = found? {
        if let Some(text) = split_header(text, &masked, &block) {
            return try_fill(&text, solve, cases);
        }
        // 本体の行（見出しの次の行から、閉じる } の行の前まで）
        let header = block.open + masked[block.open..].find('\n').ok_or(Unclear)?;
        let body = header + 1;
        let last = masked[..block.close].rfind('\n').map_or(body, |n| n + 1);
        // 閉じる } の行に、文がある
        if masked[last..block.close].contains("read") {
            return Err(Unclear);
        }
        let ranges = read_ranges(&masked, body, last)?;
        let indent_of = |line: &str| line[..line.len() - line.trim_start().len()].to_string();
        let indent = match ranges.first() {
            Some((start, end)) => indent_of(&text[*start..*end]),
            None => masked[body..last]
                .lines()
                .find(|line| !line.trim().is_empty())
                .map_or(INDENT.to_string(), indent_of),
        };
        let code = format!("{indent}{}", solve.join(&format!("\n{indent}")));
        if !ranges.is_empty() {
            return Ok(replaced(replace_ranges(text, &ranges, &code)));
        }
        let (before, after) = text.split_at(header);
        return Ok(inserted(format!("{before}\n{code}{after}")));
    }
    let ranges = read_ranges(&masked, 0, masked.len())?;
    if !ranges.is_empty() {
        return Ok(replaced(replace_ranges(text, &ranges, &whole(&ranges))));
    }
    Ok(inserted(insert_lines(
        text,
        header_end(text),
        &whole(&[]),
        true,
    )))
}

// 問題文の法（決まった値が 1 種類だけのとき）。998244353・10^9+7 は、「余り」「法」「mod」のどれかがあるとき。
// ほかの値（10007 など）は「〜で割った余り」と書かれているとき
fn modulus(statement_html: &str) -> Option<String> {
    static VALUES: OnceLock<[(Regex, &'static str); 3]> = OnceLock::new();
    static WORD: OnceLock<Regex> = OnceLock::new();
    static OTHER: OnceLock<Regex> = OnceLock::new();
    static COLOR: OnceLock<Regex> = OnceLock::new();
    static COMMA: OnceLock<Regex> = OnceLock::new();
    let values = VALUES.get_or_init(|| {
        [
            (r"(?:^|[^0-9])998244353(?:$|[^0-9])", "998244353"),
            (r"(?:^|[^0-9])1000000007(?:$|[^0-9])", "1000000007"),
            (
                r"(?:^|[^0-9])10\s*\^\s*(?:9|\{\s*9\s*\})\s*\+\s*7(?:$|[^0-9])",
                "1000000007",
            ),
        ]
        .map(|(pattern, value)| (Regex::new(pattern).unwrap(), value))
    });
    let word =
        WORD.get_or_init(|| Regex::new(r"余り|あまり|剰余|を法|(?i:\\?[bp]?mod\b)").unwrap());
    let other = OTHER.get_or_init(|| {
        Regex::new(r"(?:^|[^0-9.^+])([1-9][0-9]{3,9})\}?\s*で割った\s*(?:余り|あまり|剰余)")
            .unwrap()
    });
    let color = COLOR.get_or_init(|| Regex::new(r"\\color\s*\{[^{}]*\}").unwrap());
    // 1,000,000,007 のような 3 桁ごとの区切り
    let comma = COMMA.get_or_init(|| Regex::new(r"[1-9][0-9]{0,2}(?:,[0-9]{3}){2,}").unwrap());
    let document = Document::from(statement_html);
    let text = problem::sections(&document.select("body"))
        .into_iter()
        .filter(|(heading, _)| heading != "制約")
        .map(|(_, section)| section.text().replace("\\,", "").replace("{,}", ""))
        .collect::<Vec<_>>()
        .join("\n");
    let text = color.replace_all(&text, "");
    let text = comma.replace_all(&text, |found: &regex::Captures| found[0].replace(',', ""));
    if !word.is_match(&text) {
        return None;
    }
    let mut found: Vec<String> = values
        .iter()
        .filter(|(pattern, _)| pattern.is_match(&text))
        .map(|(_, value)| value.to_string())
        .chain(other.captures_iter(&text).map(|found| found[1].to_string()))
        .collect();
    found.sort();
    found.dedup();
    match &found[..] {
        [value] => Some(value.clone()),
        _ => None,
    }
}

// 問題文から決めた設定の行（mod・@precision・@eps）
pub fn settings(statement_html: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(value) = modulus(statement_html) {
        lines.push(format!("mod {value}"));
    }
    if let Some(tolerance) = problem::output_tolerance(statement_html) {
        lines.push(format!("@precision {PRECISION}"));
        lines.push(format!("@eps 1e-{}", tolerance.exponent));
    }
    lines
}

// 設定の行を、ファイルの先頭（題のコメントと、今ある設定の後）に入れる。同じ設定があれば、mod と @eps は
// 問題の値に置き換え、@precision は今のままにする
pub fn with_settings(text: &str, settings: &[String]) -> String {
    let mut text = text.to_string();
    let mut added: Vec<&str> = Vec::new();
    for setting in settings {
        let name = setting.split_whitespace().next().unwrap_or_default();
        match setting_range(&text, name) {
            Some(_) if name == "@precision" => {}
            Some((start, end)) => text.replace_range(start..end, setting),
            None => added.push(setting),
        }
    }
    if added.is_empty() {
        return text;
    }
    let at = header_end(&text);
    let blank = !text[..at].lines().any(|line| is_setting(line.trim()));
    insert_lines(&text, at, &added.join("\n"), blank)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn statement(body: &str, constraints: &str, output: &str) -> String {
        format!(
            "<section><h3>問題文</h3><p>{body}</p></section><section><h3>制約</h3><ul><li>{constraints}</li></ul></section><section><h3>出力</h3><p>{output}</p></section>"
        )
    }

    #[test]
    fn fills_after_the_settings_and_replaces_the_marked_block() {
        let first = fill("", &lines(&["read N: int"]), false).text;
        assert_eq!(first, "fn main() {\n    read N: int\n    \n}\n");
        let text = "mod 998244353\n// 雛形\n\nfn f(x) { x }\n";
        let filled = fill(text, &lines(&["read N: int"]), false).text;
        assert_eq!(
            filled,
            "mod 998244353\n// 雛形\n\nfn main() {\n    read N: int\n    \n}\n\nfn f(x) { x }\n"
        );
        // もう一度押すと、main の先頭の read だけを置き換える
        let again = fill(&filled, &lines(&["read M: int"]), false).text;
        assert_eq!(again, filled.replace("read N", "read M"));
    }

    #[test]
    fn replaces_the_reads_of_the_template_in_place() {
        let text = "// 題\n\nmod 998244353\n//mod 7\n\n// 定数\n\nconst K = 1\n\n// メイン\n\nread n: int, a: [(int, int); n]\nread b: int\nprint(1)\n\nfn f(x) {\n    read y: int\n}\n";
        assert_eq!(
            fill(text, &lines(&["read N: int"]), false).text,
            text.replace(
                "read n: int, a: [(int, int); n]\nread b: int",
                "read N: int"
            )
        );
        assert_eq!(
            fill(text, &lines(&["read N: int"]), true).text,
            text.replace(
                "read n: int, a: [(int, int); n]\nread b: int",
                "testcases {\n    read N: int\n    \n}"
            )
        );
        // read がなければ、設定の後（見出しのコメントの前）
        let text = "// 題\n\nmod 998244353\n//mod 7\n\n// 定数\n\nconst K = 1\n";
        assert_eq!(
            fill(text, &lines(&["read N: int"]), false).text,
            text.replace(
                "//mod 7\n",
                "//mod 7\n\nfn main() {\n    read N: int\n    \n}\n"
            )
        );
        // 複数行の read は触らない
        assert!(
            fill("read (\n  n: int\n)\n", &lines(&["read N: int"]), false)
                .text
                .contains("  n: int\n)")
        );
    }

    // read は、テストケースが 1 つなら fn main() に、複数なら testcases に入れる（D-289）
    #[test]
    fn puts_the_reads_in_main_or_testcases() {
        let solve = lines(&["read N: int", "read A: [int; N]"]);
        let body = "    read N: int\n    read A: [int; N]\n";
        // 最上位の仮の read は、囲んだものに置き換える（コメントの中の代入や read は、実行文に数えない）
        let text =
            "const K = 1\n\nread n: int\n\nfn f(x) {\n    x\n}\n\n/*\nread z: int\ns = 1\n*/\n";
        assert_eq!(
            fill(text, &solve, false).text,
            text.replacen(
                "read n: int\n",
                &format!("fn main() {{\n{body}    \n}}\n"),
                1
            )
        );
        assert_eq!(
            fill(text, &solve, true).text,
            text.replacen(
                "read n: int\n",
                &format!("testcases {{\n{body}    \n}}\n"),
                1
            )
        );
        // 雛形の fn main() は、複数の問題では testcases に書き換える。逆も同じ
        let main = "fn main() {\n    read n: int\n    print(n)\n}\n";
        let cases = main.replace("fn main() {", "testcases {");
        let filled = main.replace("    read n: int\n", body);
        for text in [main, &cases] {
            assert_eq!(fill(text, &solve, false).text, filled);
            assert_eq!(
                fill(text, &solve, true).text,
                filled.replace("fn main() {", "testcases {")
            );
        }
        assert_eq!(
            fill("fn main() {}\n", &solve, false).text,
            format!("fn main() {{\n{body}}}\n")
        );
        // 回数を自分で書いた testcases は、そのまま使う
        assert_eq!(
            fill("testcases(3) {\n}\n", &solve, true).text,
            format!("testcases(3) {{\n{body}}}\n")
        );
        // 最上位に実行文があると fn main は使えないので、read だけを書く
        assert_eq!(
            fill("read n: int\nprint(n)\n", &solve, false).text,
            "read N: int\nread A: [int; N]\nprint(n)\n"
        );
    }

    #[test]
    fn skips_comments_and_strings_when_reading_the_top_level() {
        let text = "s = \"/* \\\" //\"\nfn f() {\n    x\n}\nsample \"\"\"\n1\n\"\"\" -> \"\"\"\n2\n\"\"\"\n/* a\nb\n*/\n// /*\nc = 1\n";
        let found: Vec<&str> = top_lines(text).into_iter().map(|(_, line)| line).collect();
        assert_eq!(
            found,
            [
                "s = \"/* \\\" //\"",
                "fn f() {",
                "}",
                "sample \"\"\"",
                "/* a",
                "// /*",
                "c = 1"
            ]
        );
    }

    // 入れ子のコメントの中の行を、最上位の文と数えない（E-13）
    #[test]
    fn skips_nested_comments_at_the_top_level() {
        let text = "/* a /* b */ c\nx = 1\n*/\nread n: int\n";
        let tops: Vec<&str> = top_lines(text).into_iter().map(|(_, line)| line).collect();
        assert_eq!(tops, ["/* a /* b */ c", "read n: int"]);
        assert_eq!(
            fill(text, &lines(&["read N: int"]), false).text,
            "/* a /* b */ c\nx = 1\n*/\nfn main() {\n    read N: int\n    \n}\n"
        );
    }

    #[test]
    fn wraps_multiple_cases_in_testcases_once() {
        let filled = fill("", &lines(&["read N: int"]), true).text;
        assert_eq!(filled, "testcases {\n    read N: int\n    \n}\n");
        let again = fill(&filled, &lines(&["read M: int"]), true).text;
        assert_eq!(again, filled.replace("read N", "read M"));
        // 自分で書いた testcases があれば、その中に入れる
        let own = fill(
            "testcases {\n    print(1)\n}\n",
            &lines(&["read N: int"]),
            true,
        );
        assert_eq!(own.text, "testcases {\n    read N: int\n    print(1)\n}\n");
    }

    #[test]
    fn writes_the_modulus_and_the_tolerance_at_the_top() {
        let html = statement(
            "答えを <var>998244353</var> で割った余りを求めよ。",
            "N",
            "答え",
        );
        assert_eq!(with_settings("", &settings(&html)), "mod 998244353\n");
        assert_eq!(
            with_settings("// 雛形\n", &settings(&html)),
            "// 雛形\n\nmod 998244353\n"
        );
        // テンプレートの法が違えば、問題の値にする
        assert_eq!(
            with_settings("mod 1000000007\nx = 1\n", &settings(&html)),
            "mod 998244353\nx = 1\n"
        );
        let html = statement("<var>10^{9}+7</var> で割った余り", "N", "答え");
        assert_eq!(with_settings("", &settings(&html)), "mod 1000000007\n");
        let html = statement(
            "確率",
            "N",
            "絶対誤差または相対誤差が <var>10^{-6}</var> 以下なら正解",
        );
        assert_eq!(
            with_settings("", &settings(&html)),
            "@precision 15\n@eps 1e-6\n"
        );
        assert_eq!(
            with_settings("@precision 20\n", &settings(&html)),
            "@precision 20\n@eps 1e-6\n"
        );
    }

    #[test]
    fn does_not_guess_the_modulus() {
        // 制約だけにある値、余りを求めない問題、値が 2 種類ある問題、長い数の一部
        for (body, constraints) in [
            ("M で割った余り", "M = 998244353"),
            ("N は 998244353 以下", "N"),
            ("998244353 か 1000000007 で割った余り", "N"),
            ("19982443530 で割った余り", "N"),
            ("5 を 1000 で割った余り、5 を 2000 で割った余り", "N"),
        ] {
            let html = statement(body, constraints, "答え");
            assert_eq!(
                with_settings("x = 1\n", &settings(&html)),
                "x = 1\n",
                "{body}"
            );
        }
    }

    #[test]
    fn reads_other_moduli() {
        for (body, value) in [
            ("<var>\\color{red}{10007}</var> で割った余り", "10007"),
            ("1,000,000,007 で割った余り", "1000000007"),
            ("<var>10^9+7</var> で割ったあまり", "1000000007"),
        ] {
            let html = statement(body, "N", "答え");
            assert_eq!(settings(&html), [format!("mod {value}")], "{body}");
        }
    }

    // 題のコメントの後に入れる。設定があれば、その続きに入れる
    #[test]
    fn puts_the_settings_after_the_title() {
        let settings = lines(&["mod 7", "@precision 15", "@eps 1e-6"]);
        assert_eq!(
            with_settings("// 題\n\n\n// 定数\nconst K = 1\n", &settings),
            "// 題\n\nmod 7\n@precision 15\n@eps 1e-6\n\n\n// 定数\nconst K = 1\n"
        );
        assert_eq!(
            with_settings("// 題\n\nmod 5\n//mod 3\n\n// 定数\n", &settings),
            "// 題\n\nmod 7\n//mod 3\n@precision 15\n@eps 1e-6\n\n// 定数\n"
        );
    }

    // 前の版が付けた目印は、目印ごと置き換える
    #[test]
    fn removes_the_old_marks() {
        let text = format!("a = 1\n{BEGIN}\nread N: int\n{END}\nprint(1)\n");
        assert_eq!(
            fill(&text, &lines(&["read M: int"]), false).text,
            "a = 1\nread M: int\nprint(1)\n"
        );
        let text = format!("testcases {{\n    {BEGIN}\n    read N: int\n    {END}\n}}\n");
        assert_eq!(
            fill(&text, &lines(&["read M: int", "read K: int"]), true).text,
            "testcases {\n    read M: int\n    read K: int\n}\n"
        );
    }

    // main の中の read は、間に何があっても残さない（同じ入力を 2 度読まない。E-2）
    #[test]
    fn replaces_every_read_in_main() {
        let solve = lines(&["read N: int", "read A: [int; N]"]);
        for (text, expected) in [
            // 空行・コメント・文を挟む
            (
                "fn main() {\n    let k = 1\n    read n: int\n\n    // 配列\n    read a: [int; n]\n    print(k)\n}\n",
                "fn main() {\n    let k = 1\n    read N: int\n    read A: [int; N]\n\n    // 配列\n    print(k)\n}\n",
            ),
            // 字下げが 2 つ・タブ
            (
                "fn main() {\n  read n: int\n  read a: [int; n]\n}\n",
                "fn main() {\n  read N: int\n  read A: [int; N]\n}\n",
            ),
            (
                "fn main() {\n\tprint(1)\n}\n",
                "fn main() {\n\tread N: int\n\tread A: [int; N]\n\tprint(1)\n}\n",
            ),
            // 次の行に続く read。繰り返しの中の read・コメントと文字列の中のものは変えない
            (
                "fn main() {\n    read n: int, // 数\n        a: [int; n]\n    /* }\n    read z: int */\n    let s = \"}\" + '}'\n    for i in 0..n {\n        read x: int\n    }\n}\n",
                "fn main() {\n    read N: int\n    read A: [int; N]\n    /* }\n    read z: int */\n    let s = \"}\" + '}'\n    for i in 0..n {\n        read x: int\n    }\n}\n",
            ),
            // 最上位でも同じ
            (
                "read n: int\n\n// 配列\nread a: [int; n]\nprint(n)\n",
                "read N: int\nread A: [int; N]\n\n// 配列\nprint(n)\n",
            ),
        ] {
            assert_eq!(fill(text, &solve, false).text, expected);
        }
    }

    // main の書き方が違っても、fn main を 2 つにしない（E-2）
    #[test]
    fn finds_main_in_other_styles() {
        let solve = lines(&["read N: int"]);
        for (text, expected) in [
            (
                "fn main() { solve() } // 終わり\n",
                "fn main() {\n    read N: int\n    solve()\n} // 終わり\n",
            ),
            (
                "fn main() -> int {\n    0\n}\n",
                "fn main() -> int {\n    read N: int\n    0\n}\n",
            ),
            (
                "fn main()\n{\n    read n: int\n}\n",
                "fn main()\n{\n    read N: int\n}\n",
            ),
        ] {
            assert_eq!(fill(text, &solve, false).text, expected);
        }
        // コメントの中の main は数えない
        assert_eq!(
            fill("/*\nfn main() {}\n*/\n", &solve, false)
                .text
                .matches("read N")
                .count(),
            1
        );
    }

    // 形を決められなければ、変えない（E-2）
    #[test]
    fn leaves_unclear_reads_alone() {
        for text in [
            "fn main() {\n    read n: int; print(n)\n}\n",
            "fn main() { read n: int; print(n) }\n",
            "fn main() {\n    read n: int }\n",
            "fn main() {\n    read n: int\n",
        ] {
            let filled = fill(text, &lines(&["read N: int"]), false);
            assert_eq!(filled.text, text);
            assert!(filled.message.contains("変えていません"));
        }
    }

    // コメント・sample・関数の中の `mod` の行と、変数への代入は、設定ではないので変えない（E-12）
    #[test]
    fn changes_only_the_settings_at_the_top_level() {
        let settings = lines(&["mod 998244353"]);
        let rest = "/*\nmod 1000000007 の問題\n*/\n\nsample \"\"\"\nmod 5\n\"\"\" -> \"\"\"\n1\n\"\"\"\n\nfn main() {\n    mod = 7\n    print(mod)\n}\n";
        assert_eq!(
            with_settings(rest, &settings),
            format!("mod 998244353\n\n{rest}")
        );
        // 設定があれば、値だけを変える（行末のコメントは残す）
        assert_eq!(
            with_settings(&format!("mod 7 // 法\n\n{rest}"), &settings),
            format!("mod 998244353 // 法\n\n{rest}")
        );
        assert_eq!(
            with_settings("mod = 7\nprint(mod)\n", &settings),
            "mod 998244353\n\nmod = 7\nprint(mod)\n"
        );
    }
}
