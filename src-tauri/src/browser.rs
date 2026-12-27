// 問題文の欄の「ブラウザ」のタブ（D-304）。通常版だけ。
// macOS の WebKit の部品（WKWebView）を、主な窓の上に重ねる。Tauri に登録しない部品なので、開いたページには
// IDE のコマンドの入り口がなく、capability・主な窓の探し方も変わらない。
// 部品はメインスレッドでしか触れないので、メインスレッドのスレッドローカルに 1 つだけ持つ。
// ログインの状態は IDE の画面・ログインの窓とは別の入れ物に残す。IDE の REVEL_SESSION は渡さない
use std::cell::RefCell;
use std::sync::{Mutex, mpsc};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, Url};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder, WebViewBuilderExtDarwin,
};

const STATE_EVENT: &str = "browser-state";
const NOTICE_EVENT: &str = "browser-notice";
const HOME: &str = "https://www.google.com/?hl=ja";
// 閲覧データの入れ物の番号（決まった値。変えるとログインの状態が引き継がれない）
const DATA_STORE: [u8; 16] = *b"acdstudio-browse";
// WKWebView の既定の名乗りには「Version/… Safari/…」がなく、Google が古い形のページを返して udm=14 も効かない
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
// Google のページの「AI モード」の入り口を隠す（押しても google_without_ai が戻す）
const HIDE_AI: &str = r#"(() => {
  if (!/(^|\.)google\.[a-z.]{2,6}$/.test(location.hostname)) return;
  let waiting = false;
  const hide = () => {
    waiting = false;
    for (const e of document.querySelectorAll('a, button, [role="button"], [role="link"]')) {
      if (/^(AI モード|AI Mode)$/.test((e.textContent || "").trim()) || /[?&]udm=50(&|$)/.test(e.getAttribute("href") || "")) {
        e.style.setProperty("display", "none", "important");
      }
    }
  };
  const later = () => {
    if (!waiting) {
      waiting = true;
      setTimeout(hide, 50);
    }
  };
  new MutationObserver(later).observe(document, { childList: true, subtree: true });
  later();
})();"#;

thread_local! {
    static VIEW: RefCell<Option<WebView>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Page {
    url: String,
    title: String,
    loading: bool,
}

static PAGE: Mutex<Page> = Mutex::new(Page {
    url: String::new(),
    title: String::new(),
    loading: false,
});

// 部品を置く場所（窓の左上からの、画面の CSS ピクセル）
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Place {
    fn rect(self) -> Option<Rect> {
        let all = [self.x, self.y, self.width, self.height];
        (all.iter().all(|value| value.is_finite()) && self.width >= 1.0 && self.height >= 1.0).then(
            || Rect {
                position: LogicalPosition::new(self.x, self.y).into(),
                size: LogicalSize::new(self.width, self.height).into(),
            },
        )
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Back,
    Forward,
    Reload,
}

fn change_page<R: Runtime>(app: &AppHandle<R>, change: impl FnOnce(&mut Page)) {
    let page = {
        let mut page = PAGE.lock().unwrap_or_else(|error| error.into_inner());
        change(&mut page);
        page.clone()
    };
    let _ = app.emit_to("main", STATE_EVENT, page);
}

// メインスレッドで動かして、結果を待つ
fn on_main<R: Runtime, T: Send + 'static>(
    app: &AppHandle<R>,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(work());
    })
    .map_err(|error| format!("ブラウザを操作できません：{error}"))?;
    receiver
        .recv()
        .map_err(|_| "ブラウザを操作できません".to_string())?
}

fn with_view<T>(work: impl FnOnce(&WebView) -> wry::Result<T>) -> Result<T, String> {
    VIEW.with_borrow(|view| {
        let view = view
            .as_ref()
            .ok_or_else(|| "ブラウザをまだ開いていません".to_string())?;
        work(view).map_err(|error| format!("ブラウザを操作できません：{error}"))
    })
}

// ページの移動の判定の中から、別のページを開く。判定を終えてから開くように、別のスレッドを通す
fn load_later<R: Runtime>(app: &AppHandle<R>, url: Url) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.run_on_main_thread(move || {
            let _ = with_view(|view| view.load_url(url.as_str()));
        });
    });
}

fn build<R: Runtime>(app: &AppHandle<R>, rect: Rect) -> Result<WebView, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主な窓がありません".to_string())?;
    let (moving, opening, downloading, loading, titled) = (
        app.clone(),
        app.clone(),
        app.clone(),
        app.clone(),
        app.clone(),
    );
    WebViewBuilder::new()
        .with_url(HOME)
        .with_bounds(rect)
        .with_focused(false)
        .with_user_agent(USER_AGENT)
        .with_data_store_identifier(DATA_STORE)
        .with_back_forward_navigation_gestures(true)
        .with_initialization_script(HIDE_AI)
        .with_navigation_handler(move |url| {
            let Ok(url) = Url::parse(&url) else {
                return false;
            };
            if let Some(url) = google_without_ai(&url) {
                load_later(&moving, url);
                return false;
            }
            allowed(&url)
        })
        // 新しい窓・タブで開くリンクも、同じ欄で開く
        .with_new_window_req_handler(move |url, _| {
            if let Ok(url) = Url::parse(&url)
                && is_web(&url)
            {
                load_later(&opening, url);
            }
            NewWindowResponse::Deny
        })
        .with_download_started_handler(move |_, _| {
            let _ = downloading.emit_to(
                "main",
                NOTICE_EVENT,
                "ここではダウンロードできません。「外で開く」で既定のブラウザを使ってください",
            );
            false
        })
        .with_on_page_load_handler(move |event, url| {
            change_page(&loading, |page| {
                if page.url != url {
                    page.title.clear();
                }
                page.url = url;
                page.loading = matches!(event, PageLoadEvent::Started);
            });
        })
        // 読み直さずに URL を変えるページのために、題名が変わったときに URL も読む
        .with_document_title_changed_handler(move |title| {
            change_page(&titled, |page| page.title = title);
            let app = titled.clone();
            let _ = with_view(|view| {
                view.evaluate_script_with_callback("location.href", move |value| {
                    if let Ok(url) = serde_json::from_str::<String>(&value)
                        && Url::parse(&url).is_ok_and(|url| is_web(&url))
                    {
                        change_page(&app, |page| page.url = url);
                    }
                })
            });
        })
        .build_as_child(&window)
        .map_err(|error| format!("ブラウザを開けません：{error}"))
}

// 部品を置く。初めてなら作って Google を開く。None なら隠す（ページは残す）
pub fn place<R: Runtime>(app: &AppHandle<R>, place: Option<Place>) -> Result<Page, String> {
    let handle = app.clone();
    on_main(app, move || {
        let rect = place.and_then(Place::rect);
        let exists = VIEW.with_borrow(|view| view.is_some());
        match rect {
            Some(rect) if exists => with_view(|view| {
                view.set_bounds(rect)?;
                view.set_visible(true)
            })?,
            Some(rect) => {
                let view = build(&handle, rect)?;
                VIEW.with_borrow_mut(|slot| *slot = Some(view));
            }
            None if exists => with_view(|view| view.set_visible(false))?,
            None => {}
        }
        Ok(PAGE
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone())
    })
}

// キー入力の行き先を IDE の画面に戻す（部品を隠したあと、設定の画面などでキーが効くように）
pub fn focus_ide<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let webview: &tauri::Webview<R> = window.as_ref();
        let _ = webview.set_focus();
    }
}

pub fn go<R: Runtime>(app: &AppHandle<R>, input: &str) -> Result<(), String> {
    let url = resolve(input)?;
    on_main(app, move || with_view(|view| view.load_url(url.as_str())))
}

pub fn act<R: Runtime>(app: &AppHandle<R>, action: Action) -> Result<(), String> {
    on_main(app, move || {
        with_view(|view| match action {
            Action::Back => view.evaluate_script("history.back()"),
            Action::Forward => view.evaluate_script("history.forward()"),
            Action::Reload => view.reload(),
        })
    })
}

// いま開いているページの URL（既定のブラウザで開くため）
pub fn current_url() -> Result<String, String> {
    let url = PAGE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .url
        .clone();
    match Url::parse(&url) {
        Ok(parsed) if is_web(&parsed) => Ok(url),
        _ => Err("開いているページがありません".to_string()),
    }
}

fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

// 移ってよい先。判定はページの中の埋め込みにも効くので、about・blob・data も許す。
// file や、ほかのアプリを開く URL（mailto など）は開かない
fn allowed(url: &Url) -> bool {
    is_web(url) || matches!(url.scheme(), "about" | "blob" | "data")
}

fn is_google(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    host.strip_prefix("google.").is_some_and(|rest| {
        (2..=6).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_lowercase() || c == '.')
    })
}

fn search_url(words: &str) -> Url {
    let mut url = Url::parse("https://www.google.com/search").expect("決まった URL");
    url.query_pairs_mut()
        .append_pair("hl", "ja")
        .append_pair("udm", "14")
        .append_pair("q", words);
    url
}

// Google の AI の表示が出るページなら、出ないページの URL を返す（そのままでよければ None）。
// 種類を選んでいない検索（「すべて」。AI による概要が出る）と「AI モード」（udm=50）は、「ウェブ」の検索（udm=14）にする。
// 画像（udm=2）・動画などの検索はそのまま
fn google_without_ai(url: &Url) -> Option<Url> {
    if !is_google(url) {
        return None;
    }
    let get = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    match url.path().trim_end_matches('/') {
        "/search" => {
            let ai = match get("udm") {
                Some(kind) => kind == "50" || kind.is_empty(),
                None => get("tbm").is_none_or(|kind| kind.is_empty()),
            };
            if !ai {
                return None;
            }
            let rest: Vec<(String, String)> = url
                .query_pairs()
                .filter(|(key, _)| key != "udm")
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            let mut changed = url.clone();
            changed
                .query_pairs_mut()
                .clear()
                .extend_pairs(rest)
                .append_pair("udm", "14");
            Some(changed)
        }
        "/ai" | "/aimode" => Some(match get("q") {
            Some(words) if !words.is_empty() => search_url(&words),
            _ => Url::parse(HOME).expect("決まった URL"),
        }),
        _ => None,
    }
}

// 「/」のない入力を URL とみなす、よくある終わり方（「v.push」のようなコードは検索にする）
const COMMON_ENDINGS: &[&str] = &[
    "com", "jp", "org", "net", "io", "dev", "app", "edu", "gov", "me", "info", "co", "xyz",
];

// URL の欄に入れた文字を、開く URL にする。URL に見えなければ Google で検索する
fn resolve(input: &str) -> Result<Url, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("URL か検索する言葉を入れてください".to_string());
    }
    let lower = input.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Url::parse(input).map_err(|_| "URL の形が正しくありません".to_string());
    }
    if let Some(url) = bare_url(input) {
        return Ok(url);
    }
    Ok(search_url(input))
}

// 「https://」を省いた URL（atcoder.jp/contests など）
fn bare_url(input: &str) -> Option<Url> {
    if input.contains(char::is_whitespace) {
        return None;
    }
    let host = input.split(['/', '?', '#']).next().unwrap_or("");
    let has_path = host.len() < input.len();
    let labels: Vec<&str> = host.split('.').collect();
    let ending = labels.last()?.to_ascii_lowercase();
    let shaped = labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && ending.len() >= 2
        && ending.chars().all(|c| c.is_ascii_alphabetic());
    if !shaped || !(has_path || COMMON_ENDINGS.contains(&ending.as_str())) {
        return None;
    }
    Url::parse(&format!("https://{input}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn opens_urls_and_searches_other_words() {
        for (input, expected) in [
            (
                "https://atcoder.jp/contests/abc452",
                "https://atcoder.jp/contests/abc452",
            ),
            (" atcoder.jp ", "https://atcoder.jp/"),
            (
                "atcoder.jp/contests/abc452?lang=ja",
                "https://atcoder.jp/contests/abc452?lang=ja",
            ),
            ("doc.rust-lang.org/std/", "https://doc.rust-lang.org/std/"),
            (
                "v.push",
                "https://www.google.com/search?hl=ja&udm=14&q=v.push",
            ),
            (
                "std::map",
                "https://www.google.com/search?hl=ja&udm=14&q=std%3A%3Amap",
            ),
            (
                "a & b.com",
                "https://www.google.com/search?hl=ja&udm=14&q=a+%26+b.com",
            ),
            ("3.14", "https://www.google.com/search?hl=ja&udm=14&q=3.14"),
            (
                "file:///etc/passwd",
                "https://www.google.com/search?hl=ja&udm=14&q=file%3A%2F%2F%2Fetc%2Fpasswd",
            ),
            (
                "累積和",
                "https://www.google.com/search?hl=ja&udm=14&q=%E7%B4%AF%E7%A9%8D%E5%92%8C",
            ),
        ] {
            assert_eq!(resolve(input).unwrap().as_str(), expected, "{input}");
        }
        assert!(resolve("  ").is_err());
        assert!(resolve("https://").is_err());
    }

    #[test]
    fn moves_google_ai_pages_to_web_search() {
        for (from, to) in [
            (
                "https://www.google.com/search?q=dp&sei=x",
                "https://www.google.com/search?q=dp&sei=x&udm=14",
            ),
            (
                "https://www.google.co.jp/search?udm=50&q=a%2Bb",
                "https://www.google.co.jp/search?q=a%2Bb&udm=14",
            ),
            (
                "https://google.com/ai?q=dp",
                "https://www.google.com/search?hl=ja&udm=14&q=dp",
            ),
            ("https://www.google.com/ai", HOME),
        ] {
            let moved = google_without_ai(&url(from)).unwrap();
            assert_eq!(moved.as_str(), to, "{from}");
            // 変えたあとのページは、もう変えない（行ったり来たりしない）
            assert_eq!(google_without_ai(&moved), None, "{from}");
        }
    }

    #[test]
    fn keeps_other_pages() {
        for same in [
            "https://www.google.com/",
            "https://www.google.com/search?q=dp&udm=14",
            "https://www.google.com/search?q=dp&udm=2",
            "https://www.google.com/search?q=dp&tbm=nws",
            "https://translate.google.com/search?q=dp",
            "https://google.evil.example.com/search?q=dp",
            "https://atcoder.jp/search?q=dp",
        ] {
            assert_eq!(google_without_ai(&url(same)), None, "{same}");
        }
    }

    #[test]
    fn refuses_files_and_other_apps() {
        for ok in [
            "https://atcoder.jp/",
            "http://localhost:8000/",
            "about:blank",
            "about:srcdoc",
        ] {
            assert!(allowed(&url(ok)), "{ok}");
        }
        for no in [
            "file:///etc/passwd",
            "mailto:a@example.com",
            "tauri://localhost/",
            "ipc://localhost/read_file",
            "javascript:alert(1)",
        ] {
            assert!(!allowed(&url(no)), "{no}");
        }
    }

    #[test]
    fn hides_when_there_is_no_room() {
        let place = |width, height| Place {
            x: 10.0,
            y: 20.0,
            width,
            height,
        };
        assert!(place(300.0, 200.0).rect().is_some());
        assert!(place(0.0, 200.0).rect().is_none());
        assert!(place(300.0, f64::NAN).rect().is_none());
    }
}
