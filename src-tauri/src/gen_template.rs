// 生成器の雛形（Phase 35 作業 1。D-259）
//
// 問題文の「入力」の形式と制約（input_gen.rs の read_shape）から、ランダムテストの生成器（examples/gen.*）を作る。
// - seed（1 つ目の引数）から、小さな入力を 1 つ作って標準出力に書く
// - 乱数：Rust は中に書いた xorshift（外部のクレートを使わない）、C++ は std::mt19937_64、Python は random.Random
// - 値の範囲はファイルの頭の定数：長さ・個数・ケースの数に使う変数は下限〜下限+7、ほかの整数は下限〜下限+9
//   （下限が負なら −10〜10。上限の数が小さければその数まで。上限が先に出てきた変数ならその値まで）、
//   実数は下限〜下限+10 の小数 2 桁、文字は制約の選択肢か英小文字 a〜c、文字列の長さは 1〜8
// - 「相異なる」などの制約は満たさず、頭のコメントに書く。クエリ・読めない行は、そこまで作ってコメントを残す
// - 2 つ目の引数（0 より大きく 1 以下の割合）があれば、計算量を測るための大きな入力を作る（Phase 45。D-270）。
//   長さ・個数と 1 つで書かれた整数（N・K など）は「制約の上限 × 割合」（下限より小さければ下限）、配列などの
//   ほかの整数は制約の範囲いっぱい、文字列の長さも「長さの上限 × 割合」。上限が読めないものは小さいまま。テストケースの数は下限にする（総和の制約で大きくなりすぎるため）
use std::collections::{HashMap, HashSet};

use crate::input_gen::{self, Field, Shape, ShapeItem, ShapeLen, ShapeValue, Upper};
use crate::language::Language;
use crate::problem::Problem;

// 名前ごとの範囲
#[derive(Debug, Clone, PartialEq, Eq)]
enum Range {
    // lo 以上、hi まで（hi は cap と var の小さいほう。どちらかはある）
    Int {
        lo: i128,
        cap: Option<i128>,
        var: Option<String>,
        // 大きさを測るとき（D-270）の下限と上限（制約のまま。上限が読めなければ None）
        low: i128,
        limit: Option<i128>,
    },
    Real {
        lo: i128,
        hi: i128,
    },
    Chars(Vec<String>),
}

// kp だけで使えない名前（kp の予約語と、生成器の中の名前。D-287）
const KP_RESERVED: &[&str] = &[
    "rword",
    "rreal",
    "read",
    "testcases",
    "memo",
    "i128",
    "f80",
    "str",
    "mint",
    "dmint",
    "deque",
    "set",
    "multiset",
    "ordset",
    "ordmultiset",
    "map",
    "hashmap",
    "hashset",
    "minheap",
    "maxheap",
    "sample",
    "brute",
    "line",
    "int1",
    "rand",
    "floor",
];
// 変数の名前に使えないもの（3 つの言語の予約語と、生成器の中の名前）
const RESERVED: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "abstract", "become", "box", "do", "final", "gen", "macro", "override",
    "priv", "try", "typeof", "unsized", "virtual", "yield", "and", "or", "not", "is", "def", "del",
    "elif", "except", "from", "global", "import", "lambda", "nonlocal", "pass", "raise", "with",
    "none", "int", "long", "double", "float", "char", "string", "auto", "bool", "case", "class",
    "default", "delete", "new", "this", "throw", "void", "switch", "union", "signed", "unsigned",
    "short", "rng", "rint", "rreal", "rpick", "rword", "rspan", "scale", "main", "seed", "sys",
    "random", "print", "min", "max", "range", "std", "cout", "argc", "argv", "len", "out",
];

// 変数の名前（小文字。英数字と _ だけ。予約語なら末尾に _）
fn ident(name: &str) -> String {
    let mut text: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if text.is_empty() || text.starts_with(|c: char| c.is_ascii_digit()) {
        text.insert(0, 'v');
    }
    if RESERVED.contains(&text.as_str()) {
        text.push('_');
    }
    text
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

struct Writer<'a> {
    language: Language,
    shape: &'a Shape,
    // 長さ・個数・ケースの数に使う名前（制約で使う名前）
    counts: HashSet<String>,
    // 名前ごとの範囲と、定数の頭の名前（例：N）。順番は初めて出てきた順
    ranges: HashMap<String, Range>,
    order: Vec<String>,
    const_names: HashMap<String, String>,
    // 文字列の長さの定数を使う名前
    string_bases: HashSet<String>,
    // テストケースの数の名前（大きさを測るときは下限にする）
    cases_base: Option<String>,
    // 1 つの値として作った変数（問題文のままの名前 → 変数の名前。制約で使う名前 → 変数の名前）
    scalars: HashMap<String, String>,
    scalar_bases: HashMap<String, String>,
    // 問題文のままの名前 → 変数の名前（W と w_i のように、小文字にすると同じになる名前を分ける。E-19）
    idents: HashMap<String, String>,
    // 長さの合計に制約がある文字列の、個数（縦の並び。E-21）
    rows: HashMap<String, ShapeLen>,
    // 上限が値どうしの関係（A_i < B_i）で、満たしていない名前 → 相手の名前
    relations: HashMap<String, String>,
    body: Vec<String>,
    indent: usize,
}

impl<'a> Writer<'a> {
    fn new(language: Language, shape: &'a Shape) -> Self {
        let base = |name: &str| name.split('_').next().unwrap_or(name).to_string();
        let mut counts = HashSet::new();
        let mut add = |len: &ShapeLen| {
            if let Some(name) = &len.name {
                counts.insert(base(name));
            }
        };
        for item in &shape.items {
            match item {
                ShapeItem::Line(_) => {}
                ShapeItem::Row { len, .. } | ShapeItem::Column { len, .. } => add(len),
                ShapeItem::Grid { rows, cols, .. } => {
                    add(rows);
                    add(cols);
                }
            }
        }
        if let Some(cases) = &shape.cases {
            counts.insert(cases.base.clone());
        }
        Writer {
            language,
            shape,
            counts,
            ranges: HashMap::new(),
            order: Vec::new(),
            const_names: HashMap::new(),
            string_bases: HashSet::new(),
            cases_base: shape.cases.as_ref().map(|cases| cases.base.clone()),
            scalars: HashMap::new(),
            scalar_bases: HashMap::new(),
            idents: HashMap::new(),
            rows: HashMap::new(),
            relations: HashMap::new(),
            body: Vec::new(),
            indent: 1,
        }
    }

    // 変数の名前。kp は、kp だけの予約語も避ける。ほかの名前の変数と同じになるなら、末尾に _ を付ける
    fn ident(&mut self, name: &str) -> String {
        if let Some(text) = self.idents.get(name) {
            return text.clone();
        }
        let mut text = ident(name);
        if self.language == Language::Kp && KP_RESERVED.contains(&text.as_str()) {
            text.push('_');
        }
        while self.idents.values().any(|used| *used == text) {
            text.push('_');
        }
        self.idents.insert(name.to_string(), text.clone());
        text
    }

    fn comment(&self) -> &'static str {
        match self.language {
            Language::Python => "#",
            Language::Rust | Language::Cpp | Language::Kp => "//",
        }
    }

    fn line(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.body
            .push(format!("{}{text}", "    ".repeat(self.indent)));
    }

    // 名前の範囲（初めて出てきたときに決める）
    fn range(&mut self, field: &Field) -> Range {
        if let Some(range) = self.ranges.get(&field.base) {
            return range.clone();
        }
        let bound = self
            .shape
            .bounds
            .get(&field.base)
            .cloned()
            .unwrap_or_default();
        let range = match field.value {
            ShapeValue::Int => {
                let (lo, mut cap) = if self.counts.contains(&field.base) {
                    let lo = bound.lower.unwrap_or(1).max(0);
                    (lo, lo + 7)
                } else {
                    match bound.lower {
                        Some(lower) if lower < 0 => (-10, 10),
                        Some(lower) => (lower, lower + 9),
                        None if self.shape.negative.contains(&field.base) => (-10, 10),
                        None => (1, 10),
                    }
                };
                let mut var = None;
                let mut limit = None;
                // 上限が、先に作った 1 つの値でない変数（同じ行の B_i など）なら、その変数の上限をたどって使う
                let mut upper = bound.upper.clone();
                for step in 0..5 {
                    match upper {
                        Some(Upper::Number(number)) => {
                            cap = cap.min(number.max(lo));
                            limit = Some(number);
                            break;
                        }
                        Some(Upper::Var(name, offset)) => {
                            if let Some(variable) = self.scalar_bases.get(&name) {
                                var = Some(match offset {
                                    0 => variable.clone(),
                                    k if k > 0 => format!("{variable} + {k}"),
                                    k => format!("{variable} - {}", -k),
                                });
                                break;
                            }
                            if step == 0 {
                                self.relations.insert(field.base.clone(), name.clone());
                            }
                            upper = self.shape.bounds.get(&name).and_then(|b| b.upper.clone());
                        }
                        None => break,
                    }
                }
                // 上限が変数のとき：個数は小さいほう、ほかの値はその変数の値まで
                let cap = if var.is_some() && !self.counts.contains(&field.base) {
                    None
                } else {
                    Some(cap)
                };
                // 大きさを測るとき：下限は制約のまま（読めなければ小さな範囲の下限）。テストケースの数は下限だけ
                let low = if self.counts.contains(&field.base) {
                    lo
                } else {
                    bound.lower.unwrap_or(lo)
                };
                let limit = if self.cases_base.as_deref() == Some(field.base.as_str()) {
                    Some(low)
                } else {
                    limit.filter(|limit| *limit >= low)
                };
                Range::Int {
                    lo,
                    cap,
                    var,
                    low,
                    limit,
                }
            }
            ShapeValue::Real => {
                let lo = bound.lower.unwrap_or(0);
                let (lo, mut hi) = if lo < 0 { (-10, 10) } else { (lo, lo + 10) };
                if let Some(Upper::Number(upper)) = bound.upper {
                    hi = hi.min(upper.max(lo));
                }
                Range::Real { lo, hi }
            }
            ShapeValue::Char | ShapeValue::Str => Range::Chars(
                self.shape
                    .chars
                    .get(&field.base)
                    .cloned()
                    .unwrap_or_else(|| ["a", "b", "c"].map(str::to_string).to_vec()),
            ),
        };
        let mut head = ident(&field.base).to_ascii_uppercase();
        while self.const_names.values().any(|name| *name == head) {
            head.push('_');
        }
        self.const_names.insert(field.base.clone(), head);
        self.ranges.insert(field.base.clone(), range.clone());
        self.order.push(field.base.clone());
        range
    }

    fn min_expr(&self, a: &str, b: &str) -> String {
        match self.language {
            Language::Rust => format!("{a}.min({b})"),
            Language::Cpp | Language::Python | Language::Kp => format!("min({a}, {b})"),
        }
    }

    // 1 つの値を作る式（Rust の実数は String、文字は &str。C++・Python の実数・文字は文字列）
    fn value(&mut self, field: &Field) -> String {
        let range = self.range(field);
        let head = self.const_names[&field.base].clone();
        let rust = self.language == Language::Rust;
        match (field.value, range) {
            (_, Range::Int { cap, var, .. }) => {
                if self.language == Language::Kp {
                    // kp の生成器は大きさの引数を受け取れないので、定数をそのまま使う（D-287）
                    let hi = match (cap, var) {
                        (Some(_), Some(var)) => self.min_expr(&format!("{head}_MAX"), &var),
                        (None, Some(var)) => var,
                        _ => format!("{head}_MAX"),
                    };
                    return format!("rint({head}_MIN, {hi})");
                }
                // 範囲は main の頭で決めた lo_*・hi_*（大きさを測るときは広げる。D-270）
                let local = local_name(&head);
                let hi = match (cap, var) {
                    (Some(_), Some(var)) => self.min_expr(&format!("hi_{local}"), &var),
                    (None, Some(var)) => var,
                    _ => format!("hi_{local}"),
                };
                if rust {
                    format!("rng.int(lo_{local}, {hi})")
                } else {
                    format!("rint(lo_{local}, {hi})")
                }
            }
            (_, Range::Real { .. }) => {
                if rust {
                    format!("rng.real({head}_MIN, {head}_MAX)")
                } else {
                    format!("rreal({head}_MIN, {head}_MAX)")
                }
            }
            (ShapeValue::Str, Range::Chars(_)) => {
                self.string_bases.insert(field.base.clone());
                let local = local_name(&head);
                if self.language == Language::Kp {
                    format!("rword({head}_CHARS, {head}_LEN_MIN, {head}_LEN_MAX)")
                } else if rust {
                    format!("rng.word({head}_CHARS, lo_{local}_len, hi_{local}_len)")
                } else {
                    format!("rword({head}_CHARS, lo_{local}_len, hi_{local}_len)")
                }
            }
            (_, Range::Chars(_)) => {
                if rust {
                    format!("rng.pick({head}_CHARS)")
                } else {
                    format!("rpick({head}_CHARS)")
                }
            }
        }
    }

    // 長さの式。名前が、先に作った 1 つの値でなければ 3（コメントで知らせる）
    fn len(&mut self, len: &ShapeLen) -> String {
        let Some(name) = &len.name else {
            return len.offset.to_string();
        };
        let Some(variable) = self.scalars.get(name).cloned() else {
            let comment = self.comment();
            self.line(format!(
                "{comment} 長さ {name} を先に作れなかったので、3 にしています"
            ));
            return "3".to_string();
        };
        let term = if len.coef == 1 {
            variable
        } else {
            format!("{} * {variable}", len.coef)
        };
        match len.offset {
            0 => term,
            k if k > 0 => format!("{term} + {k}"),
            k => format!("{term} - {}", -k),
        }
    }

    // 行の出力（値は式か変数）
    fn print(&mut self, values: &[String]) {
        let text = match self.language {
            Language::Rust => format!(
                "println!(\"{}\", {});",
                vec!["{}"; values.len()].join(" "),
                values.join(", ")
            ),
            Language::Cpp => format!("cout << {} << '\\n';", values.join(" << ' ' << ")),
            Language::Python | Language::Kp => format!("print({})", values.join(", ")),
        };
        self.line(text);
    }

    fn assign(&mut self, name: &str, expr: &str) {
        let text = match self.language {
            Language::Rust => format!("let {name} = {expr};"),
            Language::Cpp => format!("auto {name} = {expr};"),
            Language::Python | Language::Kp => format!("{name} = {expr}"),
        };
        self.line(text);
    }

    // count 回くり返す（ブロックを開く）。閉じるのは close
    fn repeat(&mut self, count: &str, counter: &str) {
        let text = match self.language {
            Language::Rust | Language::Kp => format!("for _ in 0..{} {{", parenthesize(count)),
            Language::Cpp => {
                format!("for (long long {counter} = 0; {counter} < {count}; {counter}++) {{")
            }
            Language::Python => format!("for _ in range({count}):"),
        };
        self.line(text);
        self.indent += 1;
    }

    fn close(&mut self) {
        self.indent -= 1;
        if self.language != Language::Python {
            self.line("}");
        }
    }

    // 1 行に並べる（横の列・格子の 1 段）
    fn print_row(&mut self, count: &str, expr: &str, counter: &str) {
        let text = match self.language {
            Language::Rust => format!(
                "println!(\"{{}}\", (0..{}).map(|_| {expr}.to_string()).collect::<Vec<_>>().join(\" \"));",
                parenthesize(count)
            ),
            Language::Cpp => format!(
                "for (long long {counter} = 0; {counter} < {count}; {counter}++) cout << ({counter} ? \" \" : \"\") << {expr};"
            ),
            Language::Python => format!("print(*[{expr} for _ in range({count})])"),
            Language::Kp => format!("print([{expr} for _ in 0..{}])", parenthesize(count)),
        };
        self.line(text);
        if self.language == Language::Cpp {
            self.line("cout << '\\n';");
        }
    }

    fn scalar(&mut self, field: &Field) -> String {
        let expr = self.value(field);
        let name = self.ident(&field.name);
        self.assign(&name, &expr);
        self.scalars.insert(field.name.clone(), name.clone());
        self.scalar_bases
            .entry(field.base.clone())
            .or_insert_with(|| name.clone());
        name
    }

    fn items(&mut self, items: &[ShapeItem]) {
        for item in items {
            match item {
                ShapeItem::Line(fields) => {
                    let names: Vec<String> =
                        fields.iter().map(|field| self.scalar(field)).collect();
                    self.print(&names);
                }
                ShapeItem::Row { field, len } => {
                    let count = self.len(len);
                    let expr = self.value(field);
                    self.print_row(&count, &expr, "_i");
                }
                ShapeItem::Column { fields, len } => {
                    let count = self.len(len);
                    for field in fields {
                        if self.shape.total_lengths.contains_key(&field.base) {
                            self.rows.insert(field.base.clone(), len.clone());
                        }
                    }
                    self.repeat(&count, "_i");
                    let names: Vec<String> = fields
                        .iter()
                        .map(|field| {
                            let expr = self.value(field);
                            let name = self.ident(&field.name);
                            self.assign(&name, &expr);
                            name
                        })
                        .collect();
                    self.print(&names);
                    self.close();
                }
                ShapeItem::Grid {
                    field,
                    rows,
                    cols,
                    spaced,
                } => {
                    let rows = self.len(rows);
                    let cols = self.len(cols);
                    self.repeat(&rows, "_i");
                    if *spaced {
                        let expr = self.value(field);
                        self.print_row(&cols, &expr, "_j");
                    } else {
                        // 1 段を cols 文字の文字列にする
                        let chars = Field {
                            value: ShapeValue::Char,
                            ..field.clone()
                        };
                        self.range(&chars);
                        let head = self.const_names[&field.base].clone();
                        let expr = match self.language {
                            Language::Rust => format!("rng.word({head}_CHARS, {cols}, {cols})"),
                            Language::Cpp | Language::Python | Language::Kp => {
                                format!("rword({head}_CHARS, {cols}, {cols})")
                            }
                        };
                        self.print(&[expr]);
                    }
                    self.close();
                }
            }
        }
    }

    // 文字列の長さの、制約の下限と上限（大きさを測るとき。D-270）。`1 ≤ |S| ≤ 2×10^5` は S の範囲として読まれる
    // 長さの合計に制約があれば、合計 ÷ 個数の上限までにする（E-21）
    fn string_len_bounds(&self, base: &str) -> (i128, Option<i128>) {
        let bound = self.shape.bounds.get(base).cloned().unwrap_or_default();
        let low = bound.lower.unwrap_or(1).max(1);
        let limit = match bound.upper {
            Some(Upper::Number(number)) if number >= low => Some(number),
            _ => None,
        };
        let Some(share) = self.length_share(base) else {
            return (low, limit);
        };
        let share = share.max(low);
        (low, Some(limit.map_or(share, |limit| limit.min(share))))
    }

    // 1 つの文字列に使える長さ（合計の上限 ÷ 個数の上限）。合計の制約がないか、個数の上限が分からなければ None
    fn length_share(&self, base: &str) -> Option<i128> {
        let rows = self.rows.get(base)?;
        let total = self.shape.total_lengths.get(base)?;
        let most = match &rows.name {
            None => 0,
            Some(name) => {
                let base = name.split('_').next().unwrap_or(name);
                match self.ranges.get(base)? {
                    Range::Int { cap, limit, .. } => (*limit).or(*cap)?,
                    _ => return None,
                }
            }
        };
        let count = i128::from(rows.coef) * most + i128::from(rows.offset);
        Some(total / count.max(1))
    }

    // main の頭で、値の範囲（lo_*・hi_*）を決める行（大きさを測るときは rspan で広げる。D-270）
    // kp の生成器は 2 つ目の引数を受け取れないので、作らない（D-287）
    fn spans(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.language == Language::Kp {
            return lines;
        }
        let declare = |lo: &str, hi: &str, call: String| match self.language {
            Language::Kp => unreachable!("kp は範囲の変数を作らない"),
            Language::Rust => format!("    let ({lo}, {hi}) = {call};"),
            Language::Cpp => format!("    auto [{lo}, {hi}] = {call};"),
            Language::Python => format!("    {lo}, {hi} = {call}"),
        };
        let call = |min: &str, max: &str, low: &str, limit: &str, count: bool| match self.language {
            Language::Kp => unreachable!("kp は範囲の変数を作らない"),
            Language::Rust => format!("rspan(scale, {min}, {max}, {low}, {limit}, {count})"),
            Language::Cpp => format!("rspan({min}, {max}, {low}, {limit}, {count})"),
            Language::Python => format!(
                "rspan({min}, {max}, {low}, {limit}, {})",
                if count { "True" } else { "False" }
            ),
        };
        let unused = match self.language {
            Language::Rust | Language::Python | Language::Kp => "_",
            Language::Cpp => "",
        };
        for base in &self.order {
            let head = &self.const_names[base];
            let local = local_name(head);
            match &self.ranges[base] {
                Range::Int {
                    lo,
                    cap,
                    low,
                    limit,
                    ..
                } => {
                    let min = format!("{head}_MIN");
                    let low_name = if low != lo {
                        format!("{head}_LOW")
                    } else {
                        min.clone()
                    };
                    // 割合で決める値：長さ・個数と、1 つで書かれた整数（入力が N だけの問題では、N の値が大きさ）。
                    // 値どうしの関係（A < B）がまだ満たせていないものは、範囲のまま
                    let count = self.counts.contains(base)
                        || (self.scalar_bases.contains_key(base)
                            && !self.relations.contains_key(base));
                    match cap {
                        Some(cap) => {
                            let max = format!("{head}_MAX");
                            let limit_name = match limit {
                                Some(limit) if limit != cap => format!("{head}_LIMIT"),
                                _ => max.clone(),
                            };
                            lines.push(declare(
                                &format!("lo_{local}"),
                                &format!("hi_{local}"),
                                call(&min, &max, &low_name, &limit_name, count),
                            ));
                        }
                        // 上限がほかの変数だけ：下限だけを決める
                        None => {
                            let hi = if unused.is_empty() {
                                format!("hi_{local}_unused")
                            } else {
                                unused.to_string()
                            };
                            lines.push(declare(
                                &format!("lo_{local}"),
                                &hi,
                                call(&min, &min, &low_name, &low_name, false),
                            ));
                        }
                    }
                }
                Range::Chars(_) if self.string_bases.contains(base) => {
                    let (low, limit) = self.string_len_bounds(base);
                    let low_name = if low != 1 {
                        format!("{head}_LEN_LOW")
                    } else {
                        format!("{head}_LEN_MIN")
                    };
                    let limit_name = match limit {
                        Some(limit) if limit != 8 => format!("{head}_LEN_LIMIT"),
                        _ => format!("{head}_LEN_MAX"),
                    };
                    // 合計を個数で割った長さは、割合をかけない（個数のほうに、もうかけている。E-21）
                    let shared = self.length_share(base).is_some();
                    let low_name = if shared { limit_name.clone() } else { low_name };
                    lines.push(declare(
                        &format!("lo_{local}_len"),
                        &format!("hi_{local}_len"),
                        call(
                            &format!("{head}_LEN_MIN"),
                            &format!("{head}_LEN_MAX"),
                            &low_name,
                            &limit_name,
                            !shared,
                        ),
                    ));
                }
                _ => {}
            }
        }
        lines
    }

    // ファイルの頭の定数
    fn constants(&self) -> Vec<String> {
        let mut lines = Vec::new();
        // 大きさを測るときの下限・上限（*_LOW・*_LIMIT）は、kp では使わない（D-287）
        let sized = self.language != Language::Kp;
        for base in &self.order {
            let head = &self.const_names[base];
            let int = |name: String, value: i128| match self.language {
                Language::Rust => format!("const {name}: i64 = {value};"),
                Language::Cpp => format!("const long long {name} = {value};"),
                Language::Python | Language::Kp => format!("{name} = {value}"),
            };
            let real = |name: String, value: i128| match self.language {
                Language::Rust => format!("const {name}: f64 = {value}.0;"),
                Language::Cpp => format!("const double {name} = {value}.0;"),
                Language::Python | Language::Kp => format!("{name} = {value}.0"),
            };
            match &self.ranges[base] {
                Range::Int {
                    lo,
                    cap,
                    var,
                    low,
                    limit,
                } => {
                    lines.push(int(format!("{head}_MIN"), *lo));
                    if let Some(cap) = cap {
                        lines.push(int(format!("{head}_MAX"), *cap));
                    }
                    // 大きさを測るとき（D-270）の下限・上限。小さな範囲と同じなら書かない
                    if sized && low != lo {
                        lines.push(int(format!("{head}_LOW"), *low));
                    }
                    if let Some(limit) = limit
                        && sized
                        && Some(limit) != cap.as_ref()
                    {
                        lines.push(int(format!("{head}_LIMIT"), *limit));
                    }
                    if let Some(var) = var {
                        lines.push(format!(
                            "{} {base} の上限は {var}（制約による）",
                            self.comment()
                        ));
                    }
                    if let Some(other) = self.relations.get(base) {
                        lines.push(format!(
                            "{} {base} が {other} 以下（未満）という制約は満たしていません。直してください",
                            self.comment()
                        ));
                    }
                }
                Range::Real { lo, hi } => {
                    lines.push(real(format!("{head}_MIN"), *lo));
                    lines.push(real(format!("{head}_MAX"), *hi));
                }
                Range::Chars(chars) => {
                    let list = chars
                        .iter()
                        .map(|c| quote(c))
                        .collect::<Vec<_>>()
                        .join(", ");
                    lines.push(match self.language {
                        Language::Rust => format!("const {head}_CHARS: &[&str] = &[{list}];"),
                        Language::Cpp => format!("const vector<string> {head}_CHARS = {{{list}}};"),
                        Language::Python | Language::Kp => format!("{head}_CHARS = [{list}]"),
                    });
                    if self.string_bases.contains(base) {
                        lines.push(int(format!("{head}_LEN_MIN"), 1));
                        lines.push(int(format!("{head}_LEN_MAX"), 8));
                        let (low, limit) = self.string_len_bounds(base);
                        let shared = self.length_share(base).is_some();
                        if sized && shared {
                            lines.push(format!(
                                "{} 大きさを測るときの {base} の長さは、合計の上限 {} ÷ 個数の上限です",
                                self.comment(),
                                self.shape.total_lengths[base]
                            ));
                        }
                        if sized && !shared && low != 1 {
                            lines.push(int(format!("{head}_LEN_LOW"), low));
                        }
                        if let Some(limit) = limit
                            && sized
                            && limit != 8
                        {
                            lines.push(int(format!("{head}_LEN_LIMIT"), limit));
                        }
                    }
                }
            }
        }
        lines
    }
}

// 定数の頭の名前（例：N・A_）から、範囲の変数の名前の後ろ（例：n・a_）
fn local_name(head: &str) -> String {
    head.to_ascii_lowercase()
}

fn parenthesize(expr: &str) -> String {
    if expr.contains(' ') {
        format!("({expr})")
    } else {
        expr.to_string()
    }
}

// 頭のコメント
fn header(language: Language, shape: Option<&Shape>, missing: Option<&str>) -> Vec<String> {
    let comment = if language == Language::Python {
        "#"
    } else {
        "//"
    };
    let origin = if cfg!(feature = "online") {
        "AtCoder Studio が問題文の「入力」の形式と制約から作りました"
    } else {
        "AtCoder Studio for local が作りました"
    };
    let mut lines = vec![
        format!("{comment} ランダムテストの生成器の雛形（{origin}）"),
        format!("{comment} - seed（1 つ目の引数）から小さな入力を 1 つ作り、標準出力に書きます"),
        if language == Language::Kp {
            format!(
                "{comment} - 「計算量」には使えません（kp の生成器は、大きさの割合を受け取れないため）"
            )
        } else {
            format!(
                "{comment} - 2 つ目の引数（0 より大きく 1 以下の割合）があれば、計算量を測るための大きな入力を作ります（AtCoder Studio の「計算量」が渡します）。長さ・個数と 1 つで書かれた整数は *_LIMIT（制約の上限）× 割合、配列などのほかの値は *_LOW〜*_LIMIT です"
            )
        },
        format!(
            "{comment} - 値の範囲は下の定数です（制約より小さくしてあります）。問題に合わせて直してください"
        ),
    ];
    if let Some(reason) = missing {
        lines.push(format!("{comment} - {reason}"));
    }
    if let Some(shape) = shape
        && !shape.unmet.is_empty()
    {
        lines.push(comment.to_string());
        lines.push(format!(
            "{comment} 満たしていない制約（自分で直してください）："
        ));
        for line in &shape.unmet {
            lines.push(format!("{comment} - {line}"));
        }
    }
    lines
}

const RUST_HELPERS: &str = r#"// 値の範囲。scale（2 つ目の引数の割合）があれば大きくする：個数は limit × scale ちょうど、ほかは low〜limit
#[allow(dead_code)]
fn rspan(scale: Option<f64>, min: i64, max: i64, low: i64, limit: i64, count: bool) -> (i64, i64) {
    match scale {
        None => (min, max),
        Some(s) if count => {
            let v = ((limit as f64 * s).round() as i64).clamp(low, limit.max(low));
            (v, v)
        }
        Some(_) => (low, limit),
    }
}

struct Rng(u64);

#[allow(dead_code)]
impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    // xorshift64
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    // lo 以上 hi 以下の整数（hi が lo より小さければ lo）
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }

    // lo 以上 hi 以下の実数（小数 2 桁）
    fn real(&mut self, lo: f64, hi: f64) -> String {
        let steps = ((hi - lo) * 100.0).max(0.0) as i64;
        format!("{:.2}", lo + self.int(0, steps) as f64 / 100.0)
    }

    fn pick(&mut self, items: &[&'static str]) -> &'static str {
        items[(self.next() % items.len() as u64) as usize]
    }

    // 長さ lo 以上 hi 以下の文字列
    fn word(&mut self, chars: &[&'static str], lo: i64, hi: i64) -> String {
        let len = self.int(lo, hi);
        (0..len).map(|_| self.pick(chars)).collect()
    }
}
"#;

const CPP_HELPERS: &str = r#"mt19937_64 rng;
// 2 つ目の引数の割合（なければ 0）
double scale = 0;

// 値の範囲。scale があれば大きくする：個数は limit × scale ちょうど、ほかは low〜limit
pair<long long, long long> rspan(long long mn, long long mx, long long low, long long limit, bool count) {
    if (scale <= 0) return {mn, mx};
    if (count) {
        long long v = llround((double)limit * scale);
        v = max(low, min(v, max(limit, low)));
        return {v, v};
    }
    return {low, limit};
}

// lo 以上 hi 以下の整数（hi が lo より小さければ lo）
long long rint(long long lo, long long hi) {
    if (hi <= lo) return lo;
    return lo + (long long)(rng() % (unsigned long long)(hi - lo + 1));
}

// lo 以上 hi 以下の実数（小数 2 桁）
string rreal(double lo, double hi) {
    long long steps = max(0LL, (long long)((hi - lo) * 100));
    ostringstream out;
    out << fixed << setprecision(2) << lo + rint(0, steps) / 100.0;
    return out.str();
}

string rpick(const vector<string>& items) { return items[rng() % items.size()]; }

// 長さ lo 以上 hi 以下の文字列
string rword(const vector<string>& chars, long long lo, long long hi) {
    long long len = rint(lo, hi);
    string s;
    for (long long i = 0; i < len; i++) s += rpick(chars);
    return s;
}
"#;

const PYTHON_HELPERS: &str = r#"rng = random.Random(int(sys.argv[1]) if len(sys.argv) > 1 else 0)
# 2 つ目の引数の割合（なければ 0）
SCALE = float(sys.argv[2]) if len(sys.argv) > 2 else 0.0


def rspan(mn, mx, low, limit, count):
    """値の範囲。SCALE があれば大きくする：個数は limit × SCALE ちょうど、ほかは low〜limit"""
    if not 0 < SCALE <= 1:
        return mn, mx
    if count:
        v = min(max(round(limit * SCALE), low), max(limit, low))
        return v, v
    return low, limit


def rint(lo, hi):
    """lo 以上 hi 以下の整数（hi が lo より小さければ lo）"""
    return lo if hi <= lo else rng.randint(lo, hi)


def rreal(lo, hi):
    """lo 以上 hi 以下の実数（小数 2 桁）"""
    return f"{lo + rint(0, max(0, int((hi - lo) * 100))) / 100:.2f}"


def rpick(items):
    return rng.choice(items)


def rword(chars, lo, hi):
    """長さ lo 以上 hi 以下の文字列"""
    return "".join(rng.choice(chars) for _ in range(rint(lo, hi)))
"#;

// 乱数の seed は、kpc が gen ブロックのプログラムの 1 つ目の引数から決める（D-287）
const KP_HELPERS: &str = r#"// lo 以上 hi 以下の整数（hi が lo より小さければ lo）
fn rint(lo: int, hi: int) -> int { rand(lo, max(lo, hi)) }

// lo 以上 hi 以下の実数（小数 2 桁）
fn rreal(lo: float, hi: float) -> float { lo + rint(0, floor((hi - lo) * 100.0)) / 100.0 }

fn rpick(items: [str]) -> str { rand_choice(items) }

// 長さ lo 以上 hi 以下の文字列
fn rword(chars: [str], lo: int, hi: int) -> str {
    s = ""
    for _ in 0..rint(lo, hi) { s += rand_choice(chars) }
    s
}
"#;

// 生成器のソースと、知らせ（読めなかったところ・満たしていない制約があるとき）
pub fn generate(problem: &Problem, language: Language) -> (String, Option<String>) {
    // 問題文のない問題（ローカル版。D-281）は、読めなかったのではなく、形式が分からない
    let shape = if problem.statement_html.is_empty() {
        Err("問題文がないので、入力の形式は分かりません".to_string())
    } else {
        input_gen::read_shape(&problem.statement_html, &problem.samples)
    };
    let comment = match language {
        Language::Python => "#",
        Language::Rust | Language::Cpp | Language::Kp => "//",
    };
    let (header_lines, constants, body, note) = match &shape {
        Ok(shape) => {
            let mut writer = Writer::new(language, shape);
            if let Some(cases) = &shape.cases {
                let name = writer.scalar(cases);
                writer.print(std::slice::from_ref(&name));
                writer.repeat(&name, "_c");
                writer.items(&shape.items);
                if let Some(stop) = &shape.stop {
                    writer.line(format!(
                        "{comment} ここから先（{stop}）は形式を読めなかったので、作っていません。書き足してください"
                    ));
                }
                if language == Language::Python
                    && writer
                        .body
                        .last()
                        .is_some_and(|l| l.trim_end().ends_with(':'))
                {
                    writer.line("pass");
                }
                writer.close();
            } else {
                writer.items(&shape.items);
                if let Some(stop) = &shape.stop {
                    writer.line(format!(
                        "{comment} ここから先（{stop}）は形式を読めなかったので、作っていません。書き足してください"
                    ));
                }
            }
            if writer.body.is_empty() {
                writer.line(format!(
                    "{comment} 入力の形式を読めませんでした。ここで入力を書き出してください"
                ));
            }
            let mut notes = Vec::new();
            if let Some(stop) = &shape.stop {
                notes.push(format!("{stop}は作っていません"));
            }
            if !shape.unmet.is_empty() {
                notes.push(format!(
                    "満たしていない制約が {} 行あります（頭のコメント）",
                    shape.unmet.len()
                ));
            }
            let mut body = writer.spans();
            body.extend(writer.body.iter().cloned());
            (
                header(language, Some(shape), None),
                writer.constants(),
                body,
                (!notes.is_empty()).then(|| format!("生成器：{}", notes.join("。"))),
            )
        }
        Err(reason) => {
            let reason = format!("{reason}。入力を書き出すところは、自分で書いてください");
            (
                header(language, None, Some(&reason)),
                Vec::new(),
                vec![format!("    {comment} ここで入力を書き出してください")],
                Some(format!("生成器：{reason}")),
            )
        }
    };
    let mut text = header_lines.join("\n");
    text.push('\n');
    // kp の gen ブロックからは、外の変数が見えないので、定数もブロックの中に書く（D-287）
    if language == Language::Kp {
        text.push_str(&format!("\n@precision 2\n\n{KP_HELPERS}\ngen {{\n"));
        for line in &constants {
            text.push_str(&format!("    {line}\n"));
        }
        if !constants.is_empty() {
            text.push('\n');
        }
        text.push_str(&format!("{}\n}}\n", body.join("\n")));
        return (text, note);
    }
    let constants = if constants.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", constants.join("\n"))
    };
    let mut body = body;
    // Python は、コメントだけの関数を書けない
    if language == Language::Python
        && body
            .iter()
            .all(|line| line.trim().is_empty() || line.trim_start().starts_with('#'))
    {
        body.push("    pass".to_string());
    }
    let body = body.join("\n");
    match language {
        Language::Kp => unreachable!("kp は上で返している"),
        Language::Rust => {
            text.push_str(&constants);
            text.push('\n');
            text.push_str(RUST_HELPERS);
            text.push_str(&format!(
                "\nfn main() {{\n    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);\n    #[allow(unused_variables)]\n    let scale: Option<f64> = std::env::args().nth(2).and_then(|s| s.parse().ok()).filter(|s: &f64| *s > 0.0 && *s <= 1.0);\n    #[allow(unused_mut, unused_variables)]\n    let mut rng = Rng::new(seed);\n{body}\n}}\n"
            ));
        }
        Language::Cpp => {
            text.push_str("#include <bits/stdc++.h>\nusing namespace std;\n");
            text.push_str(&constants);
            text.push('\n');
            text.push_str(CPP_HELPERS);
            text.push_str(&format!(
                "\nint main(int argc, char* argv[]) {{\n    rng.seed(argc > 1 ? strtoull(argv[1], nullptr, 10) : 0);\n    if (argc > 2) {{\n        scale = atof(argv[2]);\n        if (!(scale > 0 && scale <= 1)) scale = 0;\n    }}\n{body}\n}}\n"
            ));
        }
        Language::Python => {
            text.push_str("import random\nimport sys\n");
            text.push_str(&constants);
            text.push('\n');
            text.push_str(PYTHON_HELPERS);
            text.push_str(&format!("\n\ndef main():\n{body}\n\n\nmain()\n"));
        }
    }
    (text, note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::Sample;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("atcoder-studio-gen-{name}-{}", std::process::id()));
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

    // 問題文（「制約」と「入力」の区画）
    fn statement(inputs: &[&str], constraints: &[&str]) -> String {
        let mut html = String::from("<div class=\"part\"><section><h3>制約</h3><ul>");
        for line in constraints {
            html.push_str(&format!("<li><var>{line}</var></li>"));
        }
        html.push_str("</ul></section></div><div class=\"part\"><section><h3>入力</h3>");
        for pre in inputs {
            html.push_str(&format!("<pre>{pre}</pre>"));
        }
        html.push_str("</section></div>");
        html
    }

    fn problem(html: &str, sample: &str) -> Problem {
        Problem {
            title: "A - 例".to_string(),
            time_limit: "2 sec".to_string(),
            memory_limit: "1024 MiB".to_string(),
            statement_html: html.to_string(),
            samples: vec![Sample {
                input: sample.to_string(),
                output: "0\n".to_string(),
            }],
        }
    }

    // 作った Rust の生成器をビルドして、seed 1〜count の出力を返す
    fn run_rust(dir: &Path, source: &str, count: u64) -> Vec<String> {
        let exe = build_rust(dir, source);
        (1..=count)
            .map(|seed| {
                let output = Command::new(&exe).arg(seed.to_string()).output().unwrap();
                assert!(output.status.success());
                String::from_utf8(output.stdout).unwrap()
            })
            .collect()
    }

    // 作った Rust の生成器をビルドする（警告も出ないこと）
    fn build_rust(dir: &Path, source: &str) -> PathBuf {
        let src = dir.join("gen.rs");
        std::fs::write(&src, source).unwrap();
        let exe = dir.join("gen");
        let output = Command::new("rustc")
            .args(["--edition", "2024", "-o"])
            .arg(&exe)
            .arg(&src)
            .current_dir(dir)
            .env("RUSTUP_AUTO_INSTALL", "0")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{source}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("warning"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        exe
    }

    // 生成器を seed と大きさの割合で動かす（D-270）
    fn run_scaled(exe: &Path, seed: u64, scale: &str) -> String {
        let output = Command::new(exe)
            .args([seed.to_string(), scale.to_string()])
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }

    // 大きさの割合（2 つ目の引数）があれば、制約の上限 × 割合の大きな入力を作る（Phase 45。D-270）
    #[test]
    fn generates_large_inputs_with_a_scale() {
        let dir = TempDir::new("scale");
        let html = statement(
            &["<var>N</var>\n<var>A_1</var> <var>A_2</var> <var>\\ldots</var> <var>A_N</var>"],
            &["1 \\leq N \\leq 2\\times 10^5", "1 \\leq A_i \\leq 10^9"],
        );
        let (source, _) = generate(&problem(&html, "3\n1 2 3\n"), Language::Rust);
        assert!(source.contains("const N_LIMIT: i64 = 200000;"), "{source}");
        assert!(
            source.contains("const A_LIMIT: i64 = 1000000000;"),
            "{source}"
        );
        let exe = build_rust(&dir.0, &source);
        // 割合 1：N は上限ちょうど、A_i は制約の範囲いっぱい
        let full = numbers(&run_scaled(&exe, 1, "1"));
        assert_eq!(full[0], 200_000);
        assert_eq!(full.len(), 200_001);
        assert!(full[1..].iter().all(|a| (1..=1_000_000_000).contains(a)));
        assert!(full[1..].iter().any(|a| *a > 1_000_000));
        // 割合 1/8：N は 25000
        assert_eq!(numbers(&run_scaled(&exe, 1, "0.125"))[0], 25_000);
        // 割合がないとき・範囲の外のときは、今までの小さな入力
        for scale in ["0", "2", "x"] {
            assert!(
                (1..=8).contains(&numbers(&run_scaled(&exe, 1, scale))[0]),
                "{scale}"
            );
        }

        // 入力が N だけ（長さに使わない 1 つの整数）でも、N の値を上限 × 割合にする
        let html = statement(&["<var>N</var>"], &["1 \\leq N \\leq 100"]);
        let (source, _) = generate(&problem(&html, "5\n"), Language::Rust);
        let exe = build_rust(&dir.0, &source);
        assert_eq!(numbers(&run_scaled(&exe, 1, "1")), vec![100]);
        assert_eq!(numbers(&run_scaled(&exe, 2, "0.5")), vec![50]);
        assert_eq!(numbers(&run_scaled(&exe, 1, "0.0078125")), vec![1]);

        // テストケースの数は下限（1）にする
        let html = statement(
            &[
                "<var>T</var>\n<var>\\mathrm{case}_1</var>\n<var>\\vdots</var>\n<var>\\mathrm{case}_T</var>",
                "<var>N</var>",
            ],
            &["1 \\leq T \\leq 10^5", "1 \\leq N \\leq 10^9"],
        );
        let (source, _) = generate(&problem(&html, "1\n5\n"), Language::Rust);
        assert!(source.contains("const T_LIMIT: i64 = 1;"), "{source}");
        let exe = build_rust(&dir.0, &source);
        assert_eq!(run_scaled(&exe, 1, "1").lines().next(), Some("1"));

        // 文字列の長さは、長さの上限 × 割合
        let html = statement(
            &["<var>S</var>"],
            &["1 \\leq |S| \\leq 1000", "S は英小文字からなる文字列"],
        );
        let (source, _) = generate(&problem(&html, "abc\n"), Language::Rust);
        assert!(
            source.contains("const S_LEN_LIMIT: i64 = 1000;"),
            "{source}"
        );
        let exe = build_rust(&dir.0, &source);
        assert_eq!(run_scaled(&exe, 1, "1").trim_end().len(), 1000);
        assert_eq!(run_scaled(&exe, 1, "0.5").trim_end().len(), 500);

        // C++・Python も同じ（処理系があるときだけ）
        let html = statement(
            &["<var>N</var>\n<var>A_1</var> <var>A_2</var> <var>\\ldots</var> <var>A_N</var>"],
            &["1 \\leq N \\leq 2\\times 10^5", "1 \\leq A_i \\leq 10^9"],
        );
        let sample = problem(&html, "3\n1 2 3\n");
        let check = |output: std::process::Output| {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let values = numbers(&String::from_utf8(output.stdout).unwrap());
            assert_eq!(values[0], 100_000);
            assert_eq!(values.len(), 100_001);
            assert!(values[1..].iter().all(|a| (1..=1_000_000_000).contains(a)));
        };
        if let Ok(compiler) = crate::cpp::find_compiler(&crate::cpp::CppSettings::default()) {
            let (source, _) = generate(&sample, Language::Cpp);
            let src = dir.0.join("scale.cpp");
            std::fs::write(&src, &source).unwrap();
            let exe = dir.0.join("scale-cpp");
            let output = Command::new(&compiler)
                .args(["-std=gnu++23", "-O2", "-Wall", "-Wextra", "-o"])
                .arg(&exe)
                .arg(&src)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            check(Command::new(&exe).args(["1", "0.5"]).output().unwrap());
        }
        if let Some(python) = ["/usr/bin/python3", "/opt/homebrew/bin/python3"]
            .into_iter()
            .find(|path| Path::new(path).is_file())
        {
            let (source, _) = generate(&sample, Language::Python);
            let src = dir.0.join("scale.py");
            std::fs::write(&src, &source).unwrap();
            check(
                Command::new(python)
                    .arg(&src)
                    .args(["1", "0.5"])
                    .output()
                    .unwrap(),
            );
        }
    }

    // 出力が、入力の形式どおりか（入力のコードを作る処理と同じ確かめ方。型は生成器と同じく、文字の選択肢も使う）
    fn assert_matches_format(html: &str, input: &str) {
        assert!(input_gen::matches_shape(html, input), "{input}");
    }

    fn numbers(input: &str) -> Vec<i64> {
        input
            .split_whitespace()
            .map(|token| token.parse().unwrap())
            .collect()
    }

    #[test]
    fn generates_small_inputs_in_the_format() {
        let dir = TempDir::new("rust");
        // 横の列：N は 1〜8、A_i は 1〜10
        let html = statement(
            &["<var>N</var>\n<var>A_1</var> <var>A_2</var> <var>\\ldots</var> <var>A_N</var>"],
            &["1 \\leq N \\leq 2\\times 10^5", "1 \\leq A_i \\leq 10^9"],
        );
        let (source, note) = generate(&problem(&html, "3\n1 2 3\n"), Language::Rust);
        assert_eq!(note, None);
        assert!(source.contains("const N_MIN: i64 = 1;\nconst N_MAX: i64 = 8;"));
        assert!(source.contains("const A_MIN: i64 = 1;\nconst A_MAX: i64 = 10;"));
        for input in run_rust(&dir.0, &source, 30) {
            assert_matches_format(&html, &input);
            let values = numbers(&input);
            assert!((1..=8).contains(&values[0]), "{input}");
            assert!(values[1..].iter().all(|a| (1..=10).contains(a)), "{input}");
        }

        // 縦の組：上限が変数（B_i ≤ N）。連結は満たさないのでコメントに書く
        let html = statement(
            &[
                "<var>N</var> <var>M</var>\n<var>A_1</var> <var>B_1</var>\n<var>\\vdots</var>\n<var>A_M</var> <var>B_M</var>",
            ],
            &[
                "2 \\leq N \\leq 10",
                "1 \\leq M \\leq \\frac{N(N-1)}{2}",
                "1 \\leq A_i \\lt B_i \\leq N",
                "与えられるグラフは連結である",
            ],
        );
        let (source, note) = generate(&problem(&html, "3 2\n1 2\n2 3\n"), Language::Rust);
        assert!(note.unwrap().contains("満たしていない制約が 1 行"));
        assert!(source.contains(
            "// 満たしていない制約（自分で直してください）：\n// - 与えられるグラフは連結である"
        ));
        // N は長さに使わないので、ほかの整数と同じ（2〜11 を上限 10 で切る）。M は長さなので 1〜8
        assert!(
            source.contains("const N_MIN: i64 = 2;\nconst N_MAX: i64 = 10;"),
            "{source}"
        );
        assert!(
            source.contains("const M_MIN: i64 = 1;\nconst M_MAX: i64 = 8;"),
            "{source}"
        );
        // B_i の上限は N（変数）。A_i の上限は B_i（同じ行の値）なので、B_i の上限の N をたどって使い、
        // A_i < B_i は満たしていないとコメントに書く
        assert!(source.contains("const A_MIN: i64 = 1;\n// A の上限は n（制約による）\n// A が B 以下（未満）という制約は満たしていません。直してください"), "{source}");
        assert!(
            source.contains("const B_MIN: i64 = 1;\n// B の上限は n（制約による）"),
            "{source}"
        );
        for input in run_rust(&dir.0, &source, 30) {
            assert_matches_format(&html, &input);
            let values = numbers(&input);
            let n = values[0];
            assert!(values[2..].iter().all(|v| (1..=n).contains(v)), "{input}");
        }

        // 格子：入力例が行ごとの文字列なので、間なし。文字は制約の . と #
        let html = statement(
            &[
                "<var>H</var> <var>W</var>\n<var>S_{1,1} S_{1,2} \\cdots S_{1,W}</var>\n<var>\\vdots</var>\n<var>S_{H,1} S_{H,2} \\cdots S_{H,W}</var>",
            ],
            &["1 \\leq H,W \\leq 10", "S_{i,j} は . または # である"],
        );
        let (source, _) = generate(&problem(&html, "2 3\n.#.\n##.\n"), Language::Rust);
        assert!(
            source.contains("const S_CHARS: &[&str] = &[\".\", \"#\"];"),
            "{source}"
        );
        for input in run_rust(&dir.0, &source, 20) {
            assert_matches_format(&html, &input);
            let mut lines = input.lines();
            let hw = numbers(lines.next().unwrap());
            let rows: Vec<&str> = lines.collect();
            assert_eq!(rows.len() as i64, hw[0]);
            assert!(
                rows.iter()
                    .all(|row| row.len() as i64 == hw[1]
                        && row.chars().all(|c| c == '.' || c == '#')),
                "{input}"
            );
        }

        // 複数のテストケース
        let html = statement(
            &[
                "<var>T</var>\n<var>\\text{case}_1</var>\n<var>\\text{case}_2</var>\n<var>\\vdots</var>\n<var>\\text{case}_T</var>",
                "<var>N</var>\n<var>A_1</var> <var>A_2</var> <var>\\ldots</var> <var>A_N</var>",
            ],
            &[
                "1 \\leq T \\leq 10",
                "1 \\leq N \\leq 10",
                "-10^9 \\leq A_i \\leq 10^9",
            ],
        );
        let (source, _) = generate(&problem(&html, "2\n1\n5\n3\n1 2 3\n"), Language::Rust);
        assert!(source.contains("const A_MIN: i64 = -10;\nconst A_MAX: i64 = 10;"));
        for input in run_rust(&dir.0, &source, 20) {
            assert_matches_format(&html, &input);
        }

        // 文字列・実数・1 文字
        let html = statement(
            &["<var>S</var>\n<var>X</var> <var>C</var>"],
            &[
                "S は英小文字からなる文字列",
                "0 \\leq X \\leq 100 は実数",
                "C は L, R のいずれか",
            ],
        );
        let (source, _) = generate(&problem(&html, "abc\n1.5 L\n"), Language::Rust);
        assert!(
            source.contains("const C_CHARS: &[&str] = &[\"L\", \"R\"];"),
            "{source}"
        );
        for input in run_rust(&dir.0, &source, 20) {
            assert_matches_format(&html, &input);
            let lines: Vec<&str> = input.lines().collect();
            assert!(
                (1..=8).contains(&lines[0].len())
                    && lines[0].chars().all(|c| ('a'..='c').contains(&c)),
                "{input}"
            );
        }
    }

    #[test]
    fn stops_at_queries_and_unreadable_statements() {
        let dir = TempDir::new("stop");
        let html = statement(
            &[
                "<var>N</var> <var>Q</var>\n<var>A_1</var> <var>\\ldots</var> <var>A_N</var>\n<var>\\text{query}_1</var>\n<var>\\vdots</var>\n<var>\\text{query}_Q</var>",
            ],
            &["1 \\leq N, Q \\leq 10"],
        );
        let (source, note) = generate(&problem(&html, "1 1\n5\n1 1\n"), Language::Rust);
        assert!(source.contains("ここから先（クエリ（q 個））は形式を読めなかったので、作っていません。書き足してください"), "{source}");
        assert!(note.unwrap().contains("クエリ（q 個）は作っていません"));
        assert_eq!(run_rust(&dir.0, &source, 3).len(), 3);
        // 「入力」の形式がない：乱数と seed の読み取りだけの雛形
        let (source, note) = generate(&problem("<p>問題文</p>", "1\n"), Language::Rust);
        assert!(note.unwrap().contains("「入力」の形式が見つかりません"));
        assert!(source.contains("// ここで入力を書き出してください"));
        assert_eq!(run_rust(&dir.0, &source, 1), [""]);
        // 問題文がない（ローカル版。D-281）
        let (source, note) = generate(&problem("", ""), Language::Rust);
        assert!(note.unwrap().contains("問題文がないので"));
        assert_eq!(run_rust(&dir.0, &source, 1), [""]);
        // Python も、書き足す前から動く（コメントだけの main() は構文の誤りになる）
        for html in ["<p>問題文</p>", ""] {
            let (source, _) = generate(&problem(html, ""), Language::Python);
            assert!(
                source.contains("\n    # ここで入力を書き出してください\n    pass\n"),
                "{source}"
            );
            let src = dir.0.join("empty.py");
            std::fs::write(&src, &source).unwrap();
            if Path::new("/usr/bin/python3").is_file() {
                let output = Command::new("/usr/bin/python3")
                    .arg(&src)
                    .arg("1")
                    .output()
                    .unwrap();
                assert!(output.status.success() && output.stdout.is_empty());
            }
        }
    }

    // C++・Python でも同じ形の出力になる（g++・python3 がなければ確かめない）
    #[test]
    fn generates_cpp_and_python_too() {
        let dir = TempDir::new("cpp-python");
        let html = statement(
            &[
                "<var>T</var>\n<var>\\text{case}_1</var>\n<var>\\vdots</var>\n<var>\\text{case}_T</var>",
                "<var>H</var> <var>W</var> <var>X</var>\n<var>S_{1,1} S_{1,2} \\cdots S_{1,W}</var>\n<var>\\vdots</var>\n<var>S_{H,1} S_{H,2} \\cdots S_{H,W}</var>\n<var>A_1</var> <var>B_1</var>\n<var>\\vdots</var>\n<var>A_H</var> <var>B_H</var>",
            ],
            &[
                "1 \\leq T \\leq 5",
                "1 \\leq H,W \\leq 10",
                "0 \\leq X \\leq 3 は実数",
                "S_{i,j} は . または # である",
                "1 \\leq A_i \\leq W",
                "-5 \\leq B_i \\leq 5",
            ],
        );
        let sample = "1\n2 3 1.5\n.#.\n##.\n1 -2\n3 4\n";
        let check = |outputs: Vec<String>| {
            for input in outputs {
                assert_matches_format(&html, &input);
            }
        };
        if let Ok(compiler) = crate::cpp::find_compiler(&crate::cpp::CppSettings::default()) {
            let (source, _) = generate(&problem(&html, sample), Language::Cpp);
            let src = dir.0.join("gen.cpp");
            std::fs::write(&src, &source).unwrap();
            let exe = dir.0.join("gen-cpp");
            let output = Command::new(&compiler)
                .args(["-std=gnu++23", "-O2", "-Wall", "-Wextra", "-o"])
                .arg(&exe)
                .arg(&src)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{source}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                output.stderr.is_empty(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            check(
                (1..=20)
                    .map(|seed| {
                        String::from_utf8(
                            Command::new(&exe)
                                .arg(seed.to_string())
                                .output()
                                .unwrap()
                                .stdout,
                        )
                        .unwrap()
                    })
                    .collect(),
            );
        }
        let python = ["/usr/bin/python3", "/opt/homebrew/bin/python3"]
            .into_iter()
            .find(|path| Path::new(path).is_file());
        if let Some(python) = python {
            let (source, _) = generate(&problem(&html, sample), Language::Python);
            let src = dir.0.join("gen.py");
            std::fs::write(&src, &source).unwrap();
            check(
                (1..=20)
                    .map(|seed| {
                        let output = Command::new(python)
                            .arg("-I")
                            .arg(&src)
                            .arg(seed.to_string())
                            .output()
                            .unwrap();
                        assert!(
                            output.status.success(),
                            "{}\n{source}",
                            String::from_utf8_lossy(&output.stderr)
                        );
                        String::from_utf8(output.stdout).unwrap()
                    })
                    .collect(),
            );
        }
        // Rust でも同じ
        let (source, _) = generate(&problem(&html, sample), Language::Rust);
        check(run_rust(&dir.0, &source, 20));
    }
}
