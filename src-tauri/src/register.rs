// 予約したときに Rated で参加登録する（Phase 57。D-302）
//
// AtCoder の参加登録は 2 段階になっている（docs/phase57/01-plan.md）。
//   1. 「参加登録」（POST /contests/{contest}/register）：Rated か Unrated かを選んでいない状態で登録される
//   2. 「Rated参加登録」（POST /contests/{contest}/rated_register に rated=true）
// 1 だけで止まると、開始から 5 分たったところで Unrated の扱いになる。そのため、送ったあとにページを読み直し、
// 「現在 Rated で参加登録しています」になっていることを確かめたときだけ成功とする。
// 送るのは、利用者が予約のボタンを押したときに、それぞれ 1 回だけ。自動では送り直さず、取り消しもしない。
use crate::session;
use crate::standings::parse_rated_range;
use crate::submit::{Remote, parse_period};
use dom_query::Document;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RegisterKind {
    // Rated で登録した
    Registered,
    // もう Rated で登録してあった（何も送っていない）
    Already,
    // 登録しなかった（何も送っていない）
    NotSent,
    // 送ったが、Rated で登録できたことを確かめられなかった（登録だけ済んだときも）
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterView {
    pub kind: RegisterKind,
    pub message: String,
}

fn view(kind: RegisterKind, message: impl Into<String>) -> RegisterView {
    RegisterView {
        kind,
        message: message.into(),
    }
}

// コンテストのトップページから読む、参加登録の状態
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    // 登録していない。「参加登録」のボタンだけで登録できる
    Open { csrf: String },
    // 登録したが、Rated か Unrated かを選んでいない
    Choose { csrf: String },
    Rated,
    Unrated,
    // 登録のページで入力が要る（企業の協賛のコンテストなど）
    NeedsInput,
    // Cloudflare の確認（Turnstile）がある
    Turnstile,
    // どれでもない（登録済みで Rated の区別がないコンテスト、ページの形が変わったときなど）
    Unknown,
}

pub fn parse_entry(html: &str, contest: &str) -> Entry {
    let document = Document::from(html);
    // 「現在<strong><u>Rated</u></strong>で参加登録しています」
    let chosen = document
        .select(".insert-participant-box .alert u")
        .text()
        .trim()
        .to_string();
    match chosen.as_str() {
        "Rated" => return Entry::Rated,
        "Unrated" => return Entry::Unrated,
        _ => {}
    }
    let form = |name: &str| {
        let action = format!("/contests/{contest}/{name}");
        document
            .select("form")
            .iter()
            .find(|form| form.attr("action").as_deref() == Some(action.as_str()))
    };
    let csrf = |form: &dom_query::Selection| {
        form.select("input[name=\"csrf_token\"]")
            .attr("value")
            .map(|value| value.to_string())
            .filter(|value| !value.is_empty())
    };
    let turnstile = html.contains("challenges.cloudflare.com/turnstile")
        || document.select(".cf-challenge, .cf-turnstile").exists();
    if let Some(form) = form("rated_register") {
        if turnstile {
            return Entry::Turnstile;
        }
        let rated = form
            .select("button[name=\"rated\"][value=\"true\"]")
            .exists();
        return match csrf(&form) {
            Some(csrf) if rated => Entry::Choose { csrf },
            _ => Entry::Unknown,
        };
    }
    if let Some(form) = form("register") {
        if turnstile {
            return Entry::Turnstile;
        }
        // csrf_token のほかに入力欄があれば、中身が分からないので送らない
        if form.select("input, select, textarea").length() != 1 {
            return Entry::NeedsInput;
        }
        return csrf(&form).map_or(Entry::Unknown, |csrf| Entry::Open { csrf });
    }
    let link = format!("/contests/{contest}/register");
    if document
        .select(".insert-participant-box a[href]")
        .iter()
        .any(|a| {
            a.attr("href")
                .is_some_and(|href| href.split('?').next() == Some(link.as_str()))
        })
    {
        return Entry::NeedsInput;
    }
    Entry::Unknown
}

fn read_page(remote: &Remote, contest: &str) -> Result<String, String> {
    let reply = remote.get(&format!("/contests/{contest}"))?;
    if reply.status != 200 {
        return Err(format!(
            "コンテストのページを読めません（HTTP {}）",
            reply.status
        ));
    }
    if session::user_screen_name(&reply.body).is_none() {
        return Err(session::NOT_LOGGED_IN.to_string());
    }
    Ok(reply.body)
}

// Rated で参加登録する。now は UNIX 時間の秒
pub fn register_rated(remote: &Remote, contest: &str, now: i64) -> RegisterView {
    let not_sent = |reason: &str| {
        view(
            RegisterKind::NotSent,
            format!("{contest} の参加登録はしていません：{reason}"),
        )
    };
    let page = match read_page(remote, contest) {
        Ok(page) => page,
        Err(error) => return not_sent(&error),
    };
    // 始まったあとは取り消せないので、送らない
    match parse_period(&page) {
        Some(period) if now < period.start => {}
        Some(_) => return not_sent("コンテストが始まっています"),
        None => return not_sent("開催期間を読めません"),
    }
    let mut entry = parse_entry(&page, contest);
    if let Entry::Open { csrf } = &entry {
        // 登録すると Rated を選べないまま残るので、Rated の対象があることを先に確かめる
        match parse_rated_range(&page) {
            Some(Some(_)) => {}
            Some(None) => return not_sent("Rated の対象がないコンテストです"),
            None => return not_sent("Rated の対象を読めません"),
        }
        let posted = remote.post(
            &format!("/contests/{contest}/register"),
            &[("csrf_token", csrf)],
        );
        // 送った結果は、返事ではなくページで確かめる（返事が届かなくても、登録はされていることがある）
        let reread = read_page(remote, contest);
        entry = match (posted, reread) {
            (_, Ok(page)) => match parse_entry(&page, contest) {
                Entry::Open { .. } => {
                    return view(
                        RegisterKind::Incomplete,
                        format!(
                            "{contest} の参加登録が受け付けられませんでした。公式ページから登録してください"
                        ),
                    );
                }
                entry => entry,
            },
            (_, Err(error)) => {
                return view(
                    RegisterKind::Incomplete,
                    format!(
                        "{contest} の参加登録を送りましたが、結果を確かめられません（{error}）。Rated かどうかを公式ページで確かめてください"
                    ),
                );
            }
        };
        match entry {
            Entry::Choose { .. } | Entry::Rated => {}
            Entry::Unrated => {
                return view(
                    RegisterKind::Incomplete,
                    format!(
                        "{contest} の参加登録は済みましたが、Rated ではなく Unrated になっています（レートが対象の外のときなど）"
                    ),
                );
            }
            _ => return left_unchosen(contest, "Rated を選ぶボタンがありません"),
        }
        if entry == Entry::Rated {
            return done(contest);
        }
    }
    match entry {
        Entry::Choose { csrf } => {
            let posted = remote.post(
                &format!("/contests/{contest}/rated_register"),
                &[("csrf_token", &csrf), ("rated", "true")],
            );
            let entry = read_page(remote, contest).map(|page| parse_entry(&page, contest));
            match (posted, entry) {
                (_, Ok(Entry::Rated)) => done(contest),
                (Err(error), _) | (_, Err(error)) => left_unchosen(contest, &error),
                _ => left_unchosen(contest, "Rated の登録が受け付けられませんでした"),
            }
        }
        Entry::Rated => view(
            RegisterKind::Already,
            format!("{contest} には、もう Rated で参加登録しています"),
        ),
        Entry::Unrated => not_sent(
            "もう Unrated で登録しています（Rated にするには、公式ページで取り消してから登録し直します）",
        ),
        Entry::NeedsInput => not_sent("登録のページで入力が要ります"),
        Entry::Turnstile => not_sent("ページに Cloudflare の確認（Turnstile）があります"),
        Entry::Open { .. } | Entry::Unknown => not_sent("ページから登録の状態を読めません"),
    }
}

fn done(contest: &str) -> RegisterView {
    view(
        RegisterKind::Registered,
        format!(
            "{contest} に Rated で参加登録しました。参加しなくてもレーティングが更新されます。取り消せるのは、開始までに公式ページからだけです"
        ),
    )
}

// 参加登録は済んだが、Rated を選べたことを確かめられない
fn left_unchosen(contest: &str, reason: &str) -> RegisterView {
    view(
        RegisterKind::Incomplete,
        format!(
            "{contest} の参加登録は済みましたが、Rated になったことを確かめられません（{reason}）。このままだと Unrated の扱いになることがあります。公式ページで確かめてください"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::TestKeychain;
    use crate::submit::tests::{Request, fake, form_fields, ok, redirect, remote, top_page};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    const NOW: i64 = 1_798_200_000;

    // 本物のページの登録の部分（2026-12-24、abc490。docs/phase57/01-plan.md）
    const OPEN: &str = r#"<form method="POST" action="/contests/x/register"><input type="hidden" name="csrf_token" value="one+/=" /><button class="btn">参加登録</button></form>"#;
    const CHOOSE: &str = r#"<form method="POST" action="/contests/x/rated_register"><input type="hidden" name="csrf_token" value="two+/="><button type="submit" name="rated" value="true">Rated参加登録</button><button type="submit" name="rated" value="false">Unrated参加登録</button></form><form method="POST" action="/contests/x/unregister"><input type="hidden" name="csrf_token" value="no"><button>参加登録を取り消す</button></form>"#;
    const RATED: &str = r#"<div class="alert alert-info text-center">現在<strong><u>Rated</u></strong>で参加登録しています。</div><form method="POST" action="/contests/x/unregister"><input type="hidden" name="csrf_token" value="no"></form>"#;
    const UNRATED: &str = r#"<div class="alert alert-info text-center">現在<strong><u>Unrated</u></strong>で参加登録しています。</div>"#;
    const LINK: &str = r#"<a class="btn" href="/contests/x/register">参加登録</a>"#;

    fn page_with(entry: &str, range: &str, start: i64) -> String {
        format!(
            "<script>var userScreenName = \"me\";</script>{}<div class=\"insert-participant-box\">{entry}</div><span class=\"mr-2\">Rated対象: {range}</span>",
            top_page(start, start + 6000)
        )
    }

    fn page(entry: &str) -> String {
        page_with(entry, " ~ 1999", NOW + 3600)
    }

    // 送った要求（パス、中身の名前と値）
    type Post = (String, Vec<(String, String)>);

    // pages は、トップページを読むたびに順に返すもの（最後のものを繰り返す）。結果と、送った要求（パスと中身）を返す
    fn run(pages: Vec<String>) -> (RegisterView, Vec<Post>) {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let nth = COUNT.fetch_add(1, Ordering::Relaxed);
        let keychain = TestKeychain::new(&format!("register-{nth}"));
        keychain.client().keychain().save("s").unwrap();
        let (base, seen) = fake(Arc::new(move |request: &Request, nth: usize| {
            if request.method == "POST" {
                redirect("/contests/x", None)
            } else {
                ok(&pages[nth.min(pages.len() - 1)])
            }
        }));
        let result = register_rated(&remote(&keychain, &base), "x", NOW);
        (result, posts(&seen))
    }

    fn posts(seen: &Arc<Mutex<Vec<Request>>>) -> Vec<Post> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|request| request.method == "POST")
            .map(|request| (request.target.clone(), form_fields(&request.body)))
            .collect()
    }

    fn field(name: &str, value: &str) -> (String, String) {
        (name.to_string(), value.to_string())
    }

    #[test]
    fn reads_entry_states() {
        let entry = |html: &str| parse_entry(&page(html), "x");
        assert_eq!(
            entry(OPEN),
            Entry::Open {
                csrf: "one+/=".to_string()
            }
        );
        assert_eq!(
            entry(CHOOSE),
            Entry::Choose {
                csrf: "two+/=".to_string()
            }
        );
        assert_eq!(entry(RATED), Entry::Rated);
        assert_eq!(entry(UNRATED), Entry::Unrated);
        assert_eq!(entry(LINK), Entry::NeedsInput);
        // csrf_token のほかに入力欄がある
        let more = OPEN.replace("<button", "<input name=\"email\"><button");
        assert_eq!(entry(&more), Entry::NeedsInput);
        let guarded = format!("{OPEN}<div class=\"cf-turnstile\"></div>");
        assert_eq!(entry(&guarded), Entry::Turnstile);
        assert_eq!(entry(""), Entry::Unknown);
        // ほかのコンテストのフォームは使わない
        assert_eq!(parse_entry(&page(OPEN), "y"), Entry::Unknown);
    }

    #[test]
    fn registers_in_two_steps() {
        let (result, sent) = run(vec![page(OPEN), page(CHOOSE), page(RATED)]);
        assert_eq!(result.kind, RegisterKind::Registered);
        assert_eq!(
            sent,
            [
                (
                    "/contests/x/register".to_string(),
                    vec![field("csrf_token", "one+/=")]
                ),
                (
                    "/contests/x/rated_register".to_string(),
                    vec![field("csrf_token", "two+/="), field("rated", "true")]
                ),
            ]
        );
        // 登録してあって選んでいなければ、2 つ目だけを送る
        let (result, sent) = run(vec![page(CHOOSE), page(RATED)]);
        assert_eq!(result.kind, RegisterKind::Registered);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "/contests/x/rated_register");
    }

    #[test]
    fn sends_nothing_when_not_needed() {
        let already = run(vec![page(RATED)]);
        assert_eq!(already.0.kind, RegisterKind::Already);
        assert!(already.1.is_empty());
        for (html, reason) in [
            (page(UNRATED), "Unrated"),
            (page(LINK), "入力"),
            (page(""), "読めません"),
            (page_with(OPEN, "-", NOW + 3600), "Rated の対象がない"),
            (page_with(OPEN, "All", NOW), "始まっています"),
            // ログインが切れている（公開のページにも同じボタンが出る）
            (page(OPEN).replace("userScreenName", "other"), "ログイン"),
        ] {
            let (result, sent) = run(vec![html]);
            assert_eq!(result.kind, RegisterKind::NotSent, "{}", result.message);
            assert!(result.message.contains(reason), "{}", result.message);
            assert!(sent.is_empty());
        }
    }

    #[test]
    fn tells_when_rated_is_not_confirmed() {
        // 登録は済んだが、選ぶボタンがない・Unrated になった・Rated にならない・登録もされない
        for (pages, posts) in [
            (vec![page(OPEN), page("")], 1),
            (vec![page(OPEN), page(UNRATED)], 1),
            (vec![page(OPEN), page(CHOOSE)], 2),
            (vec![page(OPEN)], 1),
        ] {
            let (result, sent) = run(pages);
            assert_eq!(result.kind, RegisterKind::Incomplete, "{}", result.message);
            // 送り直さない
            assert_eq!(sent.len(), posts, "{}", result.message);
        }
    }

    #[test]
    fn needs_login() {
        let keychain = TestKeychain::new("register-logged-out");
        let (base, seen) = fake(Arc::new(|_: &Request, _: usize| ok("")));
        let result = register_rated(&remote(&keychain, &base), "x", NOW);
        assert_eq!(result.kind, RegisterKind::NotSent);
        assert!(result.message.contains("ログイン"), "{}", result.message);
        assert!(seen.lock().unwrap().is_empty());
    }
}
