// 順位表から、自分の順位・予想パフォーマンス・各問題の予想 diff を計算する（Phase 21。D-230〜D-233）。
// 計算は、SPEC の D-231・D-232 と、元の版の利用者からもらった説明（2026-11-29）から書いた（元の版のコードは写していない）。
// T5b で、元の版 0.3.9 の standings.rs を読み、初参加の APerf・Rated の範囲の読み方・AHC の見分けの決め方を合わせた（コードは写していない）。
// SPEC との違い（docs/windows-features-plan.md の 4 章の決めたこと 7・9・10）：初参加を 1200 にする境は ABC430 を含む側、
// 予想 diff を出さない場合に「全員が解いた」を足す、予想 perf の上限は「上端＋401」（説明の「ABC なら 2399」とは違う）。
// どの関数もファイルを読み書きしない（順位表の中身はメモリの中だけで使う。D-233）。自分の ID は、エラーの文に出さない
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ---- 順位表の JSON（使う欄だけ）----
// 欄の名前のうち Rating・OldRating・Competitions・Fixed は、元の版の利用者の説明で分かったもの。
// ほかの欄（StandingsData・TaskInfo・TaskResults・Rank・IsRated・UserScreenName・Score・TotalResult・Count など）の名前は推測（未確認）

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Standings {
    #[serde(default)]
    fixed: bool,
    #[serde(default)]
    task_info: Vec<TaskInfo>,
    standings_data: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TaskInfo {
    #[serde(default)]
    assignment: String,
    task_screen_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    #[serde(default)]
    rank: u32,
    #[serde(default)]
    user_screen_name: String,
    #[serde(default)]
    is_rated: bool,
    #[serde(default)]
    rating: Option<f64>,
    #[serde(default)]
    old_rating: Option<f64>,
    #[serde(default)]
    competitions: Option<u32>,
    #[serde(default)]
    task_results: HashMap<String, TaskResult>,
    #[serde(default)]
    total_result: TotalResult,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct TaskResult {
    #[serde(default)]
    score: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct TotalResult {
    #[serde(default)]
    count: Option<u32>,
}

impl Row {
    // 提出がある（参加した）
    fn submitted(&self) -> bool {
        self.total_result.count.unwrap_or(0) > 0
    }

    // そのコンテストの前のレート。終わったあと（Fixed が true）は OldRating、開催中は Rating
    fn before_rating(&self, fixed: bool) -> f64 {
        if fixed {
            self.old_rating.unwrap_or(0.0)
        } else {
            self.rating.unwrap_or(0.0)
        }
    }

    fn score(&self, task: &str) -> f64 {
        self.task_results
            .get(task)
            .and_then(|result| result.score)
            .unwrap_or(0.0)
    }
}

pub const FORMAT_ERROR: &str =
    "順位表の形が分かりません（AtCoder のページの作りが変わったのかもしれません）";

// ---- コンテストのトップのページ ----

// Rated の範囲（トップのページの「Rated対象: …」）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RatedRange {
    // 「-」
    Unrated,
    // 「 ~ 1999」は upper が Some(1999)。「2000 ~ 」と「All」は None（上端なし）
    Rated { upper: Option<i64> },
    // 書かれていない・読めない
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestInfo {
    // <title> から終わりの「 - AtCoder」を外したもの
    pub name: String,
    // UNIX 時間（秒）
    pub start: i64,
    pub end: i64,
    pub rated: RatedRange,
}

// トップのページから読む。開催期間が読めなければ None
pub fn parse_contest_top(html: &str) -> Option<ContestInfo> {
    let period = crate::submit::parse_period(html)?;
    Some(ContestInfo {
        name: contest_name(html),
        start: period.start,
        end: period.end,
        rated: rated_range(html),
    })
}

fn contest_name(html: &str) -> String {
    let Some(from) = html.find("<title>") else {
        return String::new();
    };
    let rest = &html[from + "<title>".len()..];
    let title = rest.find("</title>").map_or("", |to| &rest[..to]).trim();
    title
        .strip_suffix(" - AtCoder")
        .unwrap_or(title)
        .trim()
        .to_string()
}

// 「Rated対象: …」か「Rated Range: …」の「…」（次の < まで。先に出てくる方）。書き方は決めたこと 13。
// 区切りは「~」と「-」（元の版 0.3.9 と同じ読み方。T5b）。「-」だけなら Rated でない。
// 下端は、空か数のときだけ読む（下端の値は使わない）
fn rated_range(html: &str) -> RatedRange {
    let Some((from, mark)) = ["Rated対象:", "Rated Range:"]
        .iter()
        .filter_map(|mark| html.find(mark).map(|from| (from, *mark)))
        .min_by_key(|(from, _)| *from)
    else {
        return RatedRange::Unknown;
    };
    let rest = &html[from + mark.len()..];
    let text = rest[..rest.find('<').unwrap_or(rest.len())].trim();
    match text {
        "-" => RatedRange::Unrated,
        "All" => RatedRange::Rated { upper: None },
        _ => match text.split_once(['~', '-']) {
            Some((lower, _))
                if !lower.trim().is_empty() && lower.trim().parse::<i64>().is_err() =>
            {
                RatedRange::Unknown
            }
            Some((_, upper)) if upper.trim().is_empty() => RatedRange::Rated { upper: None },
            Some((_, upper)) => {
                upper
                    .trim()
                    .parse()
                    .map_or(RatedRange::Unknown, |upper| RatedRange::Rated {
                        upper: Some(upper),
                    })
            }
            None => RatedRange::Unknown,
        },
    }
}

// AHC（ヒューリスティック）か。コンテスト ID が ahc で始まるか、名前に「heuristic」（大文字・小文字を区別しない。
// 元の版 0.3.9 と同じ。T5b）か「ヒューリスティック」が入る
pub fn is_heuristic(contest: &str, name: &str) -> bool {
    contest.starts_with("ahc")
        || name.to_lowercase().contains("heuristic")
        || name.contains("ヒューリスティック")
}

// ---- 計算 ----

// 初参加の APerf を 1200 にする境：2025-11-01T00:00:00+09:00（ABC430 の開始 2025-11-01T21:00:00+09:00 を含む。決めたこと 7）
pub const NEW_INITIAL_FROM: i64 = 1_761_922_800;

// 内部のレート（AtCoder Problems の inverse_adjust_rating と同じ式。元の版の利用者の説明による）。
// レートが 0 以下か、参加回数が 0 なら None
pub fn inner_rating(rating: f64, competitions: u32) -> Option<f64> {
    if rating.is_nan() || rating <= 0.0 || competitions == 0 {
        return None;
    }
    // 400 以下は、表示用に縮めた値を戻す
    let rating = if rating <= 400.0 {
        400.0 * (1.0 - (400.0 / rating).ln())
    } else {
        rating
    };
    // 参加回数が少ない人は、表示のレートが低く抑えられているので、その分を足す
    let n = f64::from(competitions);
    let adjustment = ((1.0 - 0.9f64.powf(2.0 * n)).sqrt() / (1.0 - 0.9f64.powf(n)) - 1.0)
        / (19f64.sqrt() - 1.0)
        * 1200.0;
    Some(rating + adjustment)
}

// 初参加の人の APerf（決めたこと 7）。境より前は、Rated の範囲の上端で決める：1199・1999 なら 800（ABC）、
// 2799 なら 1000（ARC）、ほかの数と上端なしは 1200（元の版 0.3.9 と同じ決め方。T5b）
pub fn initial_aperf(start: i64, upper: Option<i64>) -> f64 {
    if start >= NEW_INITIAL_FROM {
        return 1200.0;
    }
    match upper {
        Some(1199) | Some(1999) => 800.0,
        Some(2799) => 1000.0,
        _ => 1200.0,
    }
}

// 強さ r の人が、x の人より上に来る見込み（AtCoder のパフォーマンスの定義の 1 人分）
fn above(x: f64, r: f64) -> f64 {
    1.0 / (1.0 + 6f64.powf((x - r) / 400.0))
}

// f が x について減っていくとき、f(x) = target になる x を二分探索で求める
fn solve_decreasing(target: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (-10_000.0f64, 10_000.0f64);
    for _ in 0..100 {
        let middle = (low + high) / 2.0;
        if f(middle) > target {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}

// Σ 1/(1+6^((x−APerf_i)/400)) = rank − 0.5 になる x（予想 perf の生の値）
pub fn raw_performance(aperfs: &[f64], rank: f64) -> f64 {
    solve_decreasing(rank - 0.5, |x| aperfs.iter().map(|&a| above(x, a)).sum())
}

// Σ 1/(1+6^((d−r_i)/400)) = solved になる d（予想 diff の生の値）
pub fn raw_difficulty(ratings: &[f64], solved: f64) -> f64 {
    solve_decreasing(solved, |d| ratings.iter().map(|&r| above(d, r)).sum())
}

// 400 以下の値を 400/e^((400−x)/400) に直す（表示の値）
pub fn positivize(value: f64) -> f64 {
    if value <= 400.0 {
        400.0 / ((400.0 - value) / 400.0).exp()
    } else {
        value
    }
}

// 予想 diff を数えるのに要る人数（D-232）
pub const MIN_DIFFICULTY_PEOPLE: usize = 40;

// ---- 画面に渡す結果 ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyResult {
    // 全体の順位（順位表の Rank）
    pub rank: u32,
    // Rated 内の順位（同順位は平均。Unrated の参加なら、Rated の人の中に入れたときの順位）
    pub rated_rank: f64,
    // Rated の参加か
    pub rated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDifficulty {
    pub task: String,
    pub difficulty: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandingsSummary {
    // 自分の結果。参加していなければ None（「参加していません」）
    pub mine: Option<MyResult>,
    // 予想 perf（近似）。出さないときは None
    pub performance: Option<i64>,
    // 問題ごとの予想 diff
    pub tasks: Vec<TaskDifficulty>,
    // 予想 perf・予想 diff を出さない理由（Rated でない・AHC など）
    pub note: Option<String>,
    // 順位表が確定している（Fixed）
    pub fixed: bool,
}

// 順位表の JSON から計算する。my_name は「自分の提出」のページの userScreenName（メモリの中だけで使う）
pub fn summarize(
    json: &str,
    my_name: Option<&str>,
    contest: &str,
    info: &ContestInfo,
) -> Result<StandingsSummary, String> {
    let standings: Standings = serde_json::from_str(json).map_err(|_| FORMAT_ERROR.to_string())?;
    let fixed = standings.fixed;
    let rows = &standings.standings_data;
    // 自分の行（提出がなければ、参加していないと見る。決めたこと 15）
    let me = my_name.and_then(|name| {
        rows.iter()
            .find(|row| row.submitted() && row.user_screen_name.eq_ignore_ascii_case(name))
    });
    let rated: Vec<&Row> = rows.iter().filter(|row| row.is_rated).collect();
    let mine = me.map(|me| {
        // 自分を除いた Rated の人のうち、上の人と同じ順位の人を数え、同順位は平均する
        let (less, equal) = rated.iter().filter(|row| !std::ptr::eq(**row, me)).fold(
            (0u32, 0u32),
            |(less, equal), row| {
                if row.rank < me.rank {
                    (less + 1, equal)
                } else if row.rank == me.rank {
                    (less, equal + 1)
                } else {
                    (less, equal)
                }
            },
        );
        MyResult {
            rank: me.rank,
            rated_rank: f64::from(less) + f64::from(equal + 2) / 2.0,
            rated: me.is_rated,
        }
    });
    let note = no_prediction_reason(contest, info);
    let upper = match info.rated {
        RatedRange::Rated { upper } => upper,
        _ => None,
    };
    let performance = match (&note, &mine) {
        (None, Some(mine)) if !rated.is_empty() => {
            let aperfs: Vec<f64> = rated
                .iter()
                .map(|row| {
                    row.competitions
                        .and_then(|n| inner_rating(row.before_rating(fixed), n))
                        .unwrap_or_else(|| initial_aperf(info.start, upper))
                })
                .collect();
            let raw = raw_performance(&aperfs, mine.rated_rank);
            // 上限は「上端＋401」。上端がないか 4000 以上なら上限なし（決めたこと 10）
            let capped = match upper {
                Some(upper) if upper < 4000 => raw.min((upper + 401) as f64),
                _ => raw,
            };
            Some(positivize(capped).round() as i64)
        }
        _ => None,
    };
    let abc = contest.starts_with("abc");
    let tasks = standings
        .task_info
        .iter()
        .map(|task| TaskDifficulty {
            task: task.task_screen_name.clone(),
            difficulty: if note.is_none() {
                difficulty_of(rows, fixed, task, abc)
            } else {
                None
            },
        })
        .collect();
    Ok(StandingsSummary {
        mine,
        performance,
        tasks,
        note,
        fixed,
    })
}

// 予想 perf・予想 diff を出さない理由（D-230）
fn no_prediction_reason(contest: &str, info: &ContestInfo) -> Option<String> {
    if is_heuristic(contest, &info.name) {
        return Some(
            "AHC（ヒューリスティック）なので、予想 perf と予想 diff は出しません".to_string(),
        );
    }
    match info.rated {
        RatedRange::Unrated => {
            Some("Rated でないコンテストなので、予想 perf と予想 diff は出しません".to_string())
        }
        RatedRange::Unknown => {
            Some("Rated の範囲が分からないので、予想 perf と予想 diff は出しません".to_string())
        }
        RatedRange::Rated { .. } => None,
    }
}

// 1 つの問題の予想 diff（D-232 と、元の版の利用者の説明）。
// 数える人は、参加したことがあり（Competitions > 0）レートが 0 より大きく、提出のある人。ABC の A・B は Rated の人だけ。
// 満点は、その問題でいちばん高い得点と見る（順位表に配点がないため。推測）。
// 数える人が 40 人未満・まだ誰も解いていない・全員が解いた問題には出さない
fn difficulty_of(rows: &[Row], fixed: bool, task: &TaskInfo, abc: bool) -> Option<i64> {
    let name = task.task_screen_name.as_str();
    let rated_only = abc && matches!(task.assignment.as_str(), "A" | "B");
    let full = rows.iter().map(|row| row.score(name)).fold(0.0, f64::max);
    if full <= 0.0 {
        return None;
    }
    let mut ratings = Vec::new();
    let mut solved = 0usize;
    for row in rows {
        if !row.submitted() || (rated_only && !row.is_rated) {
            continue;
        }
        let Some(rating) = row
            .competitions
            .and_then(|n| inner_rating(row.before_rating(fixed), n))
        else {
            continue;
        };
        ratings.push(rating);
        if row.score(name) >= full {
            solved += 1;
        }
    }
    if ratings.len() < MIN_DIFFICULTY_PEOPLE || solved == 0 || solved == ratings.len() {
        return None;
    }
    Some(positivize(raw_difficulty(&ratings, solved as f64)).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const AFTER: i64 = NEW_INITIAL_FROM + 86_400;
    // 名前はどれも偽のもの
    const ME: &str = "tester_me";

    fn info(rated: RatedRange, start: i64) -> ContestInfo {
        ContestInfo {
            name: "AtCoder Beginner Contest 999".to_string(),
            start,
            end: start + 6000,
            rated,
        }
    }

    fn abc() -> ContestInfo {
        info(RatedRange::Rated { upper: Some(1999) }, AFTER)
    }

    // 順位表の 1 行。scores は（問題、得点）。scores が空なら提出なし
    fn row(
        name: &str,
        rank: u32,
        rated: bool,
        rating: f64,
        competitions: u32,
        scores: &[(&str, f64)],
    ) -> Value {
        let results: serde_json::Map<String, Value> = scores
            .iter()
            .map(|(task, score)| (task.to_string(), json!({ "Score": score })))
            .collect();
        json!({
            "Rank": rank,
            "UserScreenName": name,
            "IsRated": rated,
            "Rating": rating,
            "OldRating": rating,
            "Competitions": competitions,
            "TaskResults": results,
            "TotalResult": { "Count": if scores.is_empty() { 0 } else { 1 } },
        })
    }

    fn standings(fixed: bool, tasks: &[(&str, &str)], rows: Vec<Value>) -> String {
        let tasks: Vec<Value> = tasks
            .iter()
            .map(|(label, task)| json!({ "Assignment": label, "TaskScreenName": task }))
            .collect();
        json!({ "Fixed": fixed, "TaskInfo": tasks, "StandingsData": rows }).to_string()
    }

    fn difficulty(summary: &StandingsSummary, task: &str) -> Option<i64> {
        summary
            .tasks
            .iter()
            .find(|entry| entry.task == task)
            .unwrap()
            .difficulty
    }

    fn close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} と {expected} の差が {tolerance} より大きい"
        );
    }

    #[test]
    fn inverts_the_displayed_rating() {
        // 参加 1 回は 1200 を足す
        close(inner_rating(1000.0, 1).unwrap(), 2200.0, 1e-6);
        // 400 以下は 400·(1 − ln(400/レート)) で戻す。参加回数が多いと、足す量はほぼ 0
        close(
            inner_rating(200.0, 100).unwrap(),
            400.0 * (1.0 - 2f64.ln()) + 0.0095,
            0.001,
        );
        assert_eq!(inner_rating(0.0, 5), None);
        assert_eq!(inner_rating(-3.0, 5), None);
        assert_eq!(inner_rating(1500.0, 0), None);
    }

    #[test]
    fn initial_aperf_follows_the_boundary() {
        // 境は 2025-11-01T00:00:00+09:00。ABC430（2025-11-01T21:00:00+09:00 開始）は境のあと、ABC429（2025-10-25）は前
        let boundary = crate::submit::parse_period(
            "var startTime = moment(\"2025-11-01T00:00:00+09:00\")\nvar endTime = moment(\"2025-11-01T21:00:00+09:00\")",
        )
        .unwrap();
        assert_eq!(boundary.start, NEW_INITIAL_FROM);
        let abc430 = boundary.end;
        let abc429 = crate::submit::parse_period(
            "var startTime = moment(\"2025-10-25T21:00:00+09:00\")\nvar endTime = moment(\"2025-10-25T22:40:00+09:00\")",
        )
        .unwrap()
        .start;
        assert_eq!(initial_aperf(abc430, Some(1999)), 1200.0);
        assert_eq!(initial_aperf(NEW_INITIAL_FROM, Some(1999)), 1200.0);
        assert_eq!(initial_aperf(abc429, Some(1999)), 800.0);
        assert_eq!(initial_aperf(NEW_INITIAL_FROM - 1, Some(2799)), 1000.0);
        assert_eq!(initial_aperf(NEW_INITIAL_FROM - 1, Some(3199)), 1200.0);
        assert_eq!(initial_aperf(NEW_INITIAL_FROM - 1, None), 1200.0);
    }

    #[test]
    fn initial_aperf_before_the_boundary_follows_the_original() {
        // 元の版 0.3.9 と同じ決め方（T5b）：上端が 1199・1999 なら 800、2799 なら 1000、ほかの数と上端なしは 1200
        let before = NEW_INITIAL_FROM - 1;
        assert_eq!(initial_aperf(before, Some(1199)), 800.0);
        assert_eq!(initial_aperf(before, Some(1999)), 800.0);
        assert_eq!(initial_aperf(before, Some(2799)), 1000.0);
        assert_eq!(initial_aperf(before, Some(1599)), 1200.0);
        assert_eq!(initial_aperf(before, Some(2399)), 1200.0);
        assert_eq!(initial_aperf(before, None), 1200.0);
        // 境のあとは、どれも 1200
        assert_eq!(initial_aperf(NEW_INITIAL_FROM, Some(1199)), 1200.0);
    }

    #[test]
    fn solves_performance_and_difficulty() {
        // 同じ APerf の人が 10 人で、順位 5.5（− 0.5 で 5）なら、その APerf
        close(raw_performance(&[1500.0; 10], 5.5), 1500.0, 0.01);
        close(raw_performance(&[1500.0], 1.0), 1500.0, 0.01);
        // 上の順位ほど高い
        assert!(raw_performance(&[1500.0; 10], 1.0) > raw_performance(&[1500.0; 10], 10.0));
        // 50 人のうち 25 人が解いたら、そのレート
        close(raw_difficulty(&[1500.0; 50], 25.0), 1500.0, 0.01);
        assert!(raw_difficulty(&[1500.0; 50], 5.0) > raw_difficulty(&[1500.0; 50], 45.0));
    }

    #[test]
    fn positivizes_low_values() {
        close(positivize(400.0), 400.0, 1e-9);
        close(positivize(0.0), 400.0 / std::f64::consts::E, 1e-9);
        close(positivize(1000.0), 1000.0, 1e-9);
    }

    fn top(title: &str, rated: Option<&str>) -> String {
        let rated = rated
            .map(|text| format!("<span class=\"mr-2\">Rated対象: {text}</span>\n"))
            .unwrap_or_default();
        format!(
            "<html><head><title>{title} - AtCoder</title></head><body>\n<script>var startTime = moment(\"2025-11-01T21:00:00+09:00\");\nvar endTime = moment(\"2025-11-01T22:40:00+09:00\");</script>\n<p class=\"small\" style=\"color: #666;\">\n<span class=\"mr-2\">参加対象: All</span>\n{rated}<span class=\"mr-2\">ペナルティ: 5分</span>\n</p></body></html>"
        )
    }

    #[test]
    fn reads_the_rated_range_from_the_top_page() {
        // 書き方は、2026-11-29 に終わったコンテストのトップのページで見たもの（ページそのものは使わない）
        let cases = [
            (Some(" ~ 1999"), RatedRange::Rated { upper: Some(1999) }),
            (Some(" ~ 2799"), RatedRange::Rated { upper: Some(2799) }),
            (Some("2000 ~ "), RatedRange::Rated { upper: None }),
            (Some("All"), RatedRange::Rated { upper: None }),
            (Some("-"), RatedRange::Unrated),
            (Some("?"), RatedRange::Unknown),
            (None, RatedRange::Unknown),
        ];
        for (text, expected) in cases {
            let info = parse_contest_top(&top("AtCoder Beginner Contest 430", text)).unwrap();
            assert_eq!(info.rated, expected, "{text:?}");
            assert_eq!(info.name, "AtCoder Beginner Contest 430");
            assert_eq!(info.end - info.start, 100 * 60);
        }
        // 開催期間がなければ読まない
        assert_eq!(parse_contest_top("<title>x - AtCoder</title>"), None);
    }

    #[test]
    fn reads_the_other_rated_range_forms() {
        // 元の版 0.3.9 と同じく、見出しの「Rated Range:」と、区切りの「-」も読む（T5b。ページそのものは使わない）
        let page = |label: &str, text: &str| {
            top("AtCoder Beginner Contest 430", Some(text)).replace("Rated対象:", label)
        };
        let cases = [
            (
                "Rated対象:",
                " - 1999",
                RatedRange::Rated { upper: Some(1999) },
            ),
            (
                "Rated対象:",
                "1200 - 2399",
                RatedRange::Rated { upper: Some(2399) },
            ),
            ("Rated対象:", "1200 - ", RatedRange::Rated { upper: None }),
            (
                "Rated対象:",
                "1200 ~ 2799",
                RatedRange::Rated { upper: Some(2799) },
            ),
            (
                "Rated Range:",
                " ~ 1999",
                RatedRange::Rated { upper: Some(1999) },
            ),
            (
                "Rated Range:",
                " - 2799",
                RatedRange::Rated { upper: Some(2799) },
            ),
            ("Rated Range:", "All", RatedRange::Rated { upper: None }),
            ("Rated Range:", "-", RatedRange::Unrated),
            ("Rated対象:", "-", RatedRange::Unrated),
            // 下端が数でなければ分からない
            ("Rated対象:", "x ~ 1999", RatedRange::Unknown),
        ];
        for (label, text, expected) in cases {
            let info = parse_contest_top(&page(label, text)).unwrap();
            assert_eq!(info.rated, expected, "{label} {text:?}");
        }
    }

    #[test]
    fn recognizes_heuristic_contests() {
        assert!(is_heuristic(
            "ahc040",
            "HACK TO THE FUTURE 2025 （AtCoder Heuristic Contest 040）"
        ));
        assert!(is_heuristic("future2099", "Sample Heuristic Contest"));
        assert!(is_heuristic("x", "ヒューリスティック コンテスト"));
        assert!(!is_heuristic("abc430", "AtCoder Beginner Contest 430"));
    }

    #[test]
    fn recognizes_heuristic_in_any_case() {
        // 元の版 0.3.9 と同じく、名前を小文字にしてから探す（T5b）
        assert!(is_heuristic("future2099", "SAMPLE HEURISTIC CONTEST"));
        assert!(is_heuristic("future2099", "sample heuristic contest"));
        assert!(!is_heuristic("arc180", "AtCoder Regular Contest 180"));
    }

    // 50 人の Rated（レート 1500、参加 100 回）と自分（25 位で、25 位の人と同じ順位）、Rated でない強い 10 人
    fn sample_rows() -> Vec<Value> {
        let mut rows = Vec::new();
        for i in 1..=50u32 {
            let solved = if i <= 25 { 100.0 } else { 0.0 };
            rows.push(row(
                &format!("user{i:02}"),
                i,
                true,
                1500.0,
                100,
                &[
                    ("abc999_a", 100.0),
                    ("abc999_b", solved),
                    ("abc999_c", solved),
                ],
            ));
        }
        rows.push(row(
            ME,
            25,
            true,
            1500.0,
            100,
            &[
                ("abc999_a", 100.0),
                ("abc999_b", 100.0),
                ("abc999_c", 100.0),
            ],
        ));
        for i in 1..=10u32 {
            rows.push(row(
                &format!("guest{i:02}"),
                50 + i,
                false,
                2000.0,
                10,
                &[
                    ("abc999_a", 100.0),
                    ("abc999_b", 100.0),
                    ("abc999_c", 100.0),
                ],
            ));
        }
        rows
    }

    const TASKS: [(&str, &str); 4] = [
        ("A", "abc999_a"),
        ("B", "abc999_b"),
        ("C", "abc999_c"),
        ("D", "abc999_d"),
    ];

    #[test]
    fn summarizes_rank_performance_and_difficulty() {
        let json = standings(true, &TASKS, sample_rows());
        let summary = summarize(&json, Some(ME), "abc999", &abc()).unwrap();
        // 全体 25 位。Rated 内は 24 人のあとに 2 人が並ぶので 25.5
        assert_eq!(
            summary.mine,
            Some(MyResult {
                rank: 25,
                rated_rank: 25.5,
                rated: true
            })
        );
        // 51 人の APerf ≒ 1500.0095 で、Σ = 25 になる x ≒ 1508.77
        assert_eq!(summary.performance, Some(1509));
        assert_eq!(summary.note, None);
        assert!(summary.fixed);
        // 全員が解いた・まだ誰も解いていない問題は出さない
        assert_eq!(difficulty(&summary, "abc999_a"), None);
        assert_eq!(difficulty(&summary, "abc999_d"), None);
        // ABC の B は Rated の人だけ：51 人のうち 26 人が解いた → ≒ 1491.25
        assert_eq!(difficulty(&summary, "abc999_b"), Some(1491));
        // C は Rated でない人も数えるので、B と違う値になる
        let c = difficulty(&summary, "abc999_c").unwrap();
        assert_ne!(c, 1491);
        // ABC でなければ、B も Rated でない人を数える（C と同じ値）
        let summary = summarize(&json, Some(ME), "arc999", &abc()).unwrap();
        assert_eq!(difficulty(&summary, "abc999_b"), Some(c));
    }

    #[test]
    fn needs_forty_people_for_difficulty() {
        let rows = |count: u32| -> String {
            let rows = (1..=count)
                .map(|i| {
                    let score = if i % 2 == 0 { 100.0 } else { 0.0 };
                    row(
                        &format!("user{i:02}"),
                        i,
                        true,
                        1500.0,
                        100,
                        &[("x_c", score)],
                    )
                })
                .collect();
            standings(true, &[("C", "x_c")], rows)
        };
        let summary = summarize(&rows(39), None, "x", &abc()).unwrap();
        assert_eq!(difficulty(&summary, "x_c"), None);
        let summary = summarize(&rows(40), None, "x", &abc()).unwrap();
        assert_eq!(difficulty(&summary, "x_c"), Some(1500));
    }

    #[test]
    fn says_not_participated_but_keeps_difficulty() {
        let json = standings(true, &TASKS, sample_rows());
        for name in [Some("tester_absent"), None] {
            let summary = summarize(&json, name, "abc999", &abc()).unwrap();
            assert_eq!(summary.mine, None);
            assert_eq!(summary.performance, None);
            assert_eq!(difficulty(&summary, "abc999_b"), Some(1491));
        }
        // 行はあっても提出がなければ、参加していない（決めたこと 15）
        let mut rows = sample_rows();
        rows.push(row("tester_idle", 70, false, 1500.0, 100, &[]));
        let json = standings(true, &TASKS, rows);
        let summary = summarize(&json, Some("tester_idle"), "abc999", &abc()).unwrap();
        assert_eq!(summary.mine, None);
        // 名前の大文字と小文字は区別しない
        let summary = summarize(&json, Some("Tester_Me"), "abc999", &abc()).unwrap();
        assert_eq!(summary.mine.map(|mine| mine.rank), Some(25));
    }

    #[test]
    fn inserts_unrated_participants_into_the_rated_ranks() {
        let mut rows: Vec<Value> = (1..=20u32)
            .map(|i| {
                row(
                    &format!("user{i:02}"),
                    i,
                    true,
                    1500.0,
                    100,
                    &[("x_a", 1.0)],
                )
            })
            .collect();
        rows.push(row(ME, 10, false, 2500.0, 30, &[("x_a", 1.0)]));
        let json = standings(true, &[("A", "x_a")], rows);
        let summary = summarize(&json, Some(ME), "x", &abc()).unwrap();
        // Rated の 9 人のあとに、10 位の人と並ぶ → 10.5
        assert_eq!(
            summary.mine,
            Some(MyResult {
                rank: 10,
                rated_rank: 10.5,
                rated: false
            })
        );
        // 自分は APerf に入れない：20 人の 1500.0095 で Σ = 10 → ちょうどその値
        assert_eq!(summary.performance, Some(1500));
    }

    #[test]
    fn gives_reasons_for_unrated_and_heuristic_contests() {
        let json = standings(true, &TASKS, sample_rows());
        let cases = [
            ("abc999", info(RatedRange::Unrated, AFTER), "Rated でない"),
            ("abc999", info(RatedRange::Unknown, AFTER), "分からない"),
            (
                "ahc999",
                info(RatedRange::Rated { upper: None }, AFTER),
                "AHC",
            ),
        ];
        for (contest, info, reason) in cases {
            let summary = summarize(&json, Some(ME), contest, &info).unwrap();
            assert!(
                summary
                    .note
                    .as_deref()
                    .is_some_and(|note| note.contains(reason)),
                "{:?}",
                summary.note
            );
            assert_eq!(summary.performance, None);
            assert!(summary.tasks.iter().all(|task| task.difficulty.is_none()));
            // 順位は出す
            assert_eq!(summary.mine.map(|mine| mine.rank), Some(25));
        }
    }

    #[test]
    fn caps_performance_at_the_upper_end_plus_401() {
        // 自分が 1 位、ほか 10 人はレート 3000：生の値は 3600 より上
        let mut rows: Vec<Value> = (2..=11u32)
            .map(|i| {
                row(
                    &format!("user{i:02}"),
                    i,
                    true,
                    3000.0,
                    100,
                    &[("x_a", 1.0)],
                )
            })
            .collect();
        rows.push(row(ME, 1, true, 3000.0, 100, &[("x_a", 1.0)]));
        let json = standings(true, &[("A", "x_a")], rows);
        let perf = |upper: Option<i64>| {
            summarize(
                &json,
                Some(ME),
                "x",
                &info(RatedRange::Rated { upper }, AFTER),
            )
            .unwrap()
            .performance
            .unwrap()
        };
        assert_eq!(perf(Some(1999)), 2400);
        assert_eq!(perf(Some(2799)), 3200);
        assert!(perf(None) > 3600);
        // 上端が 4000 以上なら上限なし
        assert_eq!(perf(Some(4000)), perf(None));
    }

    #[test]
    fn uses_old_rating_after_fixed_and_rating_while_running() {
        let mut rows: Vec<Value> = (1..=10u32)
            .map(|i| {
                let mut value = row(
                    &format!("user{i:02}"),
                    i,
                    true,
                    1500.0,
                    100,
                    &[("x_a", 1.0)],
                );
                value["Rating"] = json!(3000.0);
                value
            })
            .collect();
        rows.push(row(ME, 11, true, 1500.0, 100, &[("x_a", 1.0)]));
        let fixed = summarize(
            &standings(true, &[("A", "x_a")], rows.clone()),
            Some(ME),
            "x",
            &info(RatedRange::Rated { upper: None }, AFTER),
        )
        .unwrap();
        let running = summarize(
            &standings(false, &[("A", "x_a")], rows),
            Some(ME),
            "x",
            &info(RatedRange::Rated { upper: None }, AFTER),
        )
        .unwrap();
        assert!(!running.fixed);
        assert!(fixed.performance.unwrap() < running.performance.unwrap());
    }

    #[test]
    fn first_timers_use_the_initial_aperf() {
        // 初参加の 11 人。自分は 6 位（Σ = 5.5）なので、ちょうど初参加の APerf になる
        let rows: Vec<Value> = (1..=11u32)
            .map(|i| {
                let name = if i == 6 {
                    ME.to_string()
                } else {
                    format!("user{i:02}")
                };
                row(&name, i, true, 0.0, 0, &[("x_a", 1.0)])
            })
            .collect();
        let json = standings(true, &[("A", "x_a")], rows);
        let perf = |start: i64| {
            summarize(
                &json,
                Some(ME),
                "x",
                &info(RatedRange::Rated { upper: Some(1999) }, start),
            )
            .unwrap()
            .performance
        };
        assert_eq!(perf(AFTER), Some(1200));
        assert_eq!(perf(NEW_INITIAL_FROM - 86_400), Some(800));
    }

    #[test]
    fn refuses_unreadable_standings_without_the_name() {
        for json in ["", "not json", "{}", "{\"StandingsData\":3}"] {
            let error = summarize(json, Some(ME), "x", &abc()).unwrap_err();
            assert_eq!(error, FORMAT_ERROR);
            assert!(!error.contains(ME));
        }
    }
}
