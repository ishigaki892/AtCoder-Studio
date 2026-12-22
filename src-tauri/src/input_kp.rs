// 作った kp の入力のコードと、ファイル先頭の設定（mod・@precision・@eps）を main.kp に書く（Phase 51。D-287）
//
// - 入力のコードは `read` の行だけで、目印のコメントは付けない（ユーザーの希望）。次の順に場所を決める
//   1. 前の版が付けた目印（BEGIN・END）があれば、目印ごと置き換える
//   2. `fn main() {`・`testcases {` があれば、その先頭の read を置き換える（なければ先頭に入れる）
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

// 最上位の行の（始まり, 行）。ブロックコメントと三重引用符の文字列の中の行は含まない
fn top_lines(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut at = 0;
    // 閉じるのを待っている印（*/ か """）
    let mut open: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        if open.is_none() && !line.starts_with([' ', '\t']) && !line.trim().is_empty() {
            found.push((at, line.trim_end()));
        }
        let mut rest = line;
        loop {
            if let Some(close) = open {
                let Some(n) = rest.find(close) else { break };
                rest = &rest[n + close.len()..];
                open = None;
                continue;
            }
            let Some(n) = rest.find(['/', '"']) else {
                break;
            };
            rest = &rest[n..];
            if rest.starts_with("//") {
                break;
            } else if let Some(after) = rest.strip_prefix("/*") {
                open = Some("*/");
                rest = after;
            } else if let Some(after) = rest.strip_prefix("\"\"\"") {
                open = Some("\"\"\"");
                rest = after;
            } else if let Some(after) = rest.strip_prefix('"') {
                // 1 行の文字列。閉じる " まで飛ばす（\" は閉じない）
                let mut escaped = false;
                let end = after.find(|c| {
                    let close = c == '"' && !escaped;
                    escaped = c == '\\' && !escaped;
                    close
                });
                rest = end.map_or("", |n| &after[n + 1..]);
            } else {
                rest = &rest[1..];
            }
        }
        at += line.len();
    }
    found
}

// 囲みの見出しの行（始まり, 終わり）。`testcases(n) {` も含む
fn block_line(text: &str, cases: bool) -> Option<(usize, usize)> {
    static MAIN_LINE: OnceLock<Regex> = OnceLock::new();
    static CASES_LINE: OnceLock<Regex> = OnceLock::new();
    let pattern = if cases {
        CASES_LINE.get_or_init(|| Regex::new(r"^testcases\b[^{]*\{\s*(?://.*)?$").unwrap())
    } else {
        MAIN_LINE.get_or_init(|| Regex::new(r"^fn\s+main\s*\(\s*\)\s*\{\s*(?://.*)?$").unwrap())
    };
    top_lines(text)
        .into_iter()
        .find(|(_, line)| pattern.is_match(line))
        .map(|(at, line)| (at, at + line.len()))
}

// 最上位に、`fn main` と一緒に書けない（か、main の中の変数を使っているかもしれない）行があるか。
// except は、これから置き換える範囲
fn has_top_statements(text: &str, except: (usize, usize)) -> bool {
    const DEFINITIONS: &[&str] = &[
        "fn ", "memo ", "memo[", "struct ", "enum ", "impl ", "const ", "mod ", "sample ",
        "sample\"", "gen ", "gen{", "brute ", "brute{", "@", "//", "/*", "*/", "\"\"\"", "}", ")",
        "]",
    ];
    top_lines(text).into_iter().any(|(at, line)| {
        !(except.0 <= at && at < except.1)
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

// 1 行で閉じている `read` の行か
fn is_read(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or_default().trim_end();
    let count = |chars: &[char]| code.matches(chars).count();
    code.starts_with("read ")
        && !code.ends_with(',')
        && count(&['(', '[', '{']) == count(&[')', ']', '}'])
}

// text の先頭から、`read` の行（行頭の空白は indent）が続く範囲（終わりの改行は含まない）
fn read_run(text: &str, indent: &str) -> Option<usize> {
    let mut end = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if !line.strip_prefix(indent).is_some_and(is_read) {
            break;
        }
        end = Some(at + line.trim_end().len());
        at += line.len();
    }
    end
}

// 最上位（行頭）の `read` の行が続く範囲の、最初のもの。Rust の雛形の input! と同じく、仮の入力として置き換える
fn top_reads(text: &str) -> Option<(usize, usize)> {
    let (at, _) = top_lines(text)
        .into_iter()
        .find(|(_, line)| line.starts_with("read "))?;
    read_run(&text[at..], "").map(|end| (at, at + end))
}

fn is_setting(line: &str) -> bool {
    line.starts_with('@') || line.starts_with("mod ")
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

// text に入力のコードを書いた結果。cases は、テストケースが複数の問題か
pub fn fill(text: &str, solve: &[String], cases: bool) -> Filled {
    // 1 行で書いた空の囲み（`fn main() {}`）は、2 行に分けてから入れる
    static EMPTY: OnceLock<Regex> = OnceLock::new();
    let empty = EMPTY.get_or_init(|| {
        Regex::new(r"(?m)^(fn[ \t]+main[ \t]*\([ \t]*\)[ \t]*\{|testcases[ \t]*\{)[ \t]*\}[ \t]*$")
            .unwrap()
    });
    let split = empty.replace(text, "$1\n}");
    let text = split.as_ref();
    let replaced = |start: usize, end: usize, code: &str| Filled {
        text: format!("{}{code}{}", &text[..start], &text[end..]),
        message: "入力のコードを置き換えました".to_string(),
    };
    let inserted = |text: String| Filled {
        text,
        message: "入力のコードを入れました".to_string(),
    };
    // もう片方の囲みだけがあれば、見出しを書き換えてから入れる（雛形の `fn main() {` を、複数の問題でも使えるように）
    if block_line(text, cases).is_none()
        && let Some((start, end)) = block_line(text, !cases)
        && (cases
            || (text[start..end].starts_with(TESTCASES) && !has_top_statements(text, (start, end))))
    {
        let header = block_header(cases);
        let text = format!("{}{header}{}", &text[..start], &text[end..]);
        return fill(&text, solve, cases);
    }
    // 最上位の except の範囲に書くコード。実行文があれば、fn main では囲まない
    let whole = |except: (usize, usize)| {
        if cases || !has_top_statements(text, except) {
            block(block_header(cases), solve)
        } else {
            solve.join("\n")
        }
    };
    let found = block_line(text, cases);
    if let Some((begin, end, indent)) = marked(text) {
        let code = if indent.is_empty() && found.is_none() {
            whole((begin, end))
        } else {
            solve.join(&format!("\n{indent}"))
        };
        return replaced(begin, end, &code);
    }
    if let Some((_, header)) = found {
        let code = format!("{INDENT}{}", solve.join(&format!("\n{INDENT}")));
        let body = (header + 1).min(text.len());
        if let Some(end) = read_run(&text[body..], INDENT) {
            return replaced(body, body + end, &code);
        }
        let (before, after) = text.split_at(header);
        return inserted(format!("{before}\n{code}{after}"));
    }
    if let Some((start, end)) = top_reads(text) {
        return replaced(start, end, &whole((start, end)));
    }
    inserted(insert_lines(text, header_end(text), &whole((0, 0)), true))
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
    let key = |line: &str| line.split_whitespace().next().map(str::to_string);
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let mut added: Vec<&str> = Vec::new();
    for setting in settings {
        match lines.iter_mut().find(|line| key(line) == key(setting)) {
            Some(_) if setting.starts_with("@precision") => {}
            Some(line) => *line = setting.clone(),
            None => added.push(setting),
        }
    }
    let text = lines.join("\n");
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
}
