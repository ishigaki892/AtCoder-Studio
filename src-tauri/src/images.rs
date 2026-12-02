// 問題文の画像（Phase 23。D-240・計画書 6 章の決めたこと F7）
//
// - 問題文の img のうち、img.atcoder.jp の決まった形の URL だけを、問題文の欄に表示するときに取得する
//   （「コンテストを作る」「この問題を作る」では取得しない。F7 の 4〜6）
// - 取得は curl（問題ページと同じ。Cookie・セッション・設定の入力は渡さない。リダイレクトはたどらない）。
//   1 秒の間隔は、問題ページの取得と同じ待ち合わせ（problem::wait_for_interval）を使う
// - アプリのフォルダの problems/<コンテスト>/images/<名前> に保存し、次からは通信しない
// - 中身の最初のバイトで PNG・JPEG・GIF・WebP と分かったものだけを、data: の URL にして返す（SVG などは出さない）
// - 大きさの上限（5 MB）は、curl の --max-filesize に頼りきらず、読む側でも見る（F7 の 9）

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;

use crate::problem::ProblemId;

// 1 問で取得する画像の数の上限（F7 の 6）
pub const MAX_IMAGES: usize = 20;
// 1 枚の大きさの上限（バイト）
pub const MAX_IMAGE_BYTES: usize = 5_000_000;
// curl に渡す上限（MAX_IMAGE_BYTES と同じ値。テストで確かめる）
const MAX_IMAGE_BYTES_ARG: &str = "5000000";
// 1 回の取得の時間の上限（問題ページと同じ）
const FETCH_TIMEOUT_SECS: &str = "20";
// 名前の拡張子の前の部分と、途中の部分の長さの上限
const MAX_PART_CHARS: usize = 100;
const MAX_ALT_CHARS: usize = 200;
const MAX_WIDTH: u32 = 2000;
const HOST: &str = "https://img.atcoder.jp/";
// 受け付ける拡張子（小文字だけ。F7 の 4）
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

// 読み込み中・読み込めなかったときに出す文（画面でも同じ文を出す）
pub const LOADING_NOTE: &str = "［画像を読み込んでいます…］";

// 形を通った画像の URL と、保存に使う名前（URL の最後の部分）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageUrl {
    pub url: String,
    pub name: String,
}

// 問題文の中の目印 1 つ（同じ URL の目印は、同じ image を指す）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub image: usize,
    pub alt: String,
    pub width: Option<u32>,
}

// 問題文の中の、取得する画像（重なりなし。20 枚まで）と目印の一覧
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Plan {
    pub images: Vec<ImageUrl>,
    pub slots: Vec<Slot>,
}

// 画面に返す、目印ごとの結果。src がなければ読み込めなかった
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageView {
    pub src: Option<String>,
    pub alt: String,
    pub width: Option<u32>,
}

// 取得の失敗
#[derive(Debug, PartialEq, Eq)]
pub enum FetchError {
    // 大きすぎる（通信の失敗ではないので、残りの画像は読む）
    TooLarge,
    // 通信の失敗（その問題の残りの画像は読まない。F7 の 10）
    Failed(String),
}

// 英数字・`_`・`-` だけの、1〜100 文字の部分か
fn is_plain_part(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= MAX_PART_CHARS
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

// Windows で使えない名前（拡張子が付いていても。大文字・小文字を問わない）。OS に依らずに断る（F7 の 4）
fn is_reserved_name(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    if matches!(lower.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let bytes = lower.as_bytes();
    bytes.len() == 4
        && (lower.starts_with("com") || lower.starts_with("lpt"))
        && (b'1'..=b'9').contains(&bytes[3])
}

// img の src が、取得してよい形か（F7 の 4）。
// `https://img.atcoder.jp/` のあとが、英数字・`_`・`-` の部分を `/` でつないだもの（途中の部分は 0 個以上）で、
// 最後の部分が「英数字・`_`・`-`（1〜100 文字）＋ 小文字の拡張子」のものだけ。前後の空白も許さない
pub fn parse_url(src: &str) -> Option<ImageUrl> {
    let rest = src.strip_prefix(HOST)?;
    let parts: Vec<&str> = rest.split('/').collect();
    let (name, middle) = parts.split_last()?;
    if !middle.iter().all(|part| is_plain_part(part)) {
        return None;
    }
    let (stem, extension) = name.rsplit_once('.')?;
    if !EXTENSIONS.contains(&extension) || !is_plain_part(stem) || is_reserved_name(stem) {
        return None;
    }
    // 形を確かめた文字だけで組み立て直す
    Some(ImageUrl {
        url: format!("{HOST}{rest}"),
        name: (*name).to_string(),
    })
}

// 中身の最初のバイトから、画像の種類（data: の URL に書く形）を決める。拡張子は見ない
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

// base64（RFC 4648。= で埋める）。依存を足さないので自分で書く（D-240）
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * i)) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

// 画像と分かったものだけを data: の URL にする
pub fn data_url(bytes: &[u8]) -> Option<String> {
    let kind = image_type(bytes)?;
    Some(format!("data:{kind};base64,{}", base64(bytes)))
}

// alt：空白と制御文字をまとめて 1 つの空白にし、200 文字まで
pub fn clean_alt(raw: Option<&str>) -> String {
    raw.unwrap_or_default()
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_ALT_CHARS)
        .collect()
}

// width：前後の空白を除いて、数字だけの 1〜2000。ほかの書き方（px・%・小数など）は使わない
pub fn clean_width(raw: Option<&str>) -> Option<u32> {
    let text = raw?.trim_matches(|c: char| c.is_ascii_whitespace());
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let width: u32 = text.parse().ok()?;
    (1..=MAX_WIDTH).contains(&width).then_some(width)
}

impl Plan {
    // 問題文の中の順に img を 1 つずつ渡し、目印にするなら目印の番号を返す（F7 の 4〜6）。
    // 形に合わないもの・名前がぶつかるもの（大文字と小文字を区別せずに同じ名前で、URL が違う）・21 枚目からは None（数えない）。
    // すでにある URL は数えずに、同じ画像の目印を足す
    pub fn admit(
        &mut self,
        src: Option<&str>,
        alt: Option<&str>,
        width: Option<&str>,
    ) -> Option<usize> {
        let url = parse_url(src?)?;
        let image = match self.images.iter().position(|image| image.url == url.url) {
            Some(index) => index,
            None => {
                if self
                    .images
                    .iter()
                    .any(|image| image.name.eq_ignore_ascii_case(&url.name))
                    || self.images.len() >= MAX_IMAGES
                {
                    return None;
                }
                self.images.push(url);
                self.images.len() - 1
            }
        };
        self.slots.push(Slot {
            image,
            alt: clean_alt(alt),
            width: clean_width(width),
        });
        Some(self.slots.len() - 1)
    }
}

// 保存先：アプリのフォルダの problems/<コンテスト>/images/（D-240。コンテストは ProblemId で確かめたもの）
fn images_dir(app_dir: &Path, id: &ProblemId) -> PathBuf {
    app_dir.join("problems").join(&id.contest).join("images")
}

// 保存してある画像を読む。大きさを先に見て、上限を超えるもの・画像でないものは使わない（F7 の 9）
fn read_saved(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_IMAGE_BYTES as u64 {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let bytes = read_limited(file, MAX_IMAGE_BYTES).ok()?;
    data_url(&bytes)
}

// 同じ問題をすぐに 2 回表示したときに、同じ画像を 2 回取得しないように、1 つずつ行う
static LOAD_LOCK: Mutex<()> = Mutex::new(());

// 計画の画像を、保存してあれば読み、なければ取得して保存し、目印ごとの結果を返す（F7 の 8〜10）。
// 通信の失敗のあとは、その問題の残りは取得しない（保存してあるものは出す）。読み込めなかったものは保存しない
pub fn load_images(
    app_dir: &Path,
    id: &ProblemId,
    plan: &Plan,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, FetchError>,
) -> Vec<ImageView> {
    let _guard = LOAD_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = images_dir(app_dir, id);
    let mut stopped = false;
    let mut sources: Vec<Option<String>> = Vec::with_capacity(plan.images.len());
    for image in &plan.images {
        let path = dir.join(&image.name);
        if let Some(src) = read_saved(&path) {
            sources.push(Some(src));
            continue;
        }
        if stopped {
            sources.push(None);
            continue;
        }
        let src = match fetch(&image.url) {
            Ok(bytes) if bytes.len() <= MAX_IMAGE_BYTES => {
                let src = data_url(&bytes);
                if src.is_some() {
                    // 保存できなくても、今回は出す（次にまた取得する）
                    let _ = crate::storage::write_atomic(&path, &bytes);
                }
                src
            }
            Ok(_) | Err(FetchError::TooLarge) => None,
            Err(FetchError::Failed(_)) => {
                stopped = true;
                None
            }
        };
        sources.push(src);
    }
    plan.slots
        .iter()
        .map(|slot| ImageView {
            src: sources.get(slot.image).cloned().flatten(),
            alt: slot.alt.clone(),
            width: slot.width,
        })
        .collect()
}

// limit バイトまで読む。超えたら読むのをやめ、読んだものは捨てる（F7 の 9）
fn read_limited(reader: impl Read, limit: usize) -> Result<Vec<u8>, FetchError> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| FetchError::Failed(format!("画像を読めません：{error}")))?;
    if bytes.len() > limit {
        return Err(FetchError::TooLarge);
    }
    Ok(bytes)
}

// 起動する curl。macOS などは問題ページと同じ /usr/bin/curl。
// Windows は windows_curl_command（%SystemRoot%\System32\curl.exe・最初の引数が --disable・CREATE_NO_WINDOW）をそのまま使う
#[cfg(not(windows))]
fn curl_command() -> Result<std::process::Command, String> {
    Ok(std::process::Command::new("/usr/bin/curl"))
}

#[cfg(windows)]
fn curl_command() -> Result<std::process::Command, String> {
    crate::session::windows_curl_command()
}

// curl に渡す引数。Cookie・セッション・設定の入力・見出しは渡さない。リダイレクトはたどらない（--location を付けない）
fn curl_args(url: &str) -> Vec<&str> {
    vec![
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--max-time",
        FETCH_TIMEOUT_SECS,
        "--max-filesize",
        MAX_IMAGE_BYTES_ARG,
        url,
    ]
}

// 画像を 1 枚取得する（アプリで使うもの。テストでは偽の関数を渡すので、通信しない）
pub fn fetch_image(url: &str) -> Result<Vec<u8>, FetchError> {
    use std::process::Stdio;
    // 形を通った URL だけを読む（呼び出し側でも確かめているが、念のため）
    if parse_url(url).is_none_or(|parsed| parsed.url != url) {
        return Err(FetchError::Failed("画像の URL の形が違います".to_string()));
    }
    crate::problem::wait_for_interval();
    let mut child = curl_command()
        .map_err(FetchError::Failed)?
        .args(curl_args(url))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| FetchError::Failed(format!("curl を起動できません：{error}")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| FetchError::Failed("curl の出力を読めません".to_string()))?;
    let bytes = match read_limited(stdout, MAX_IMAGE_BYTES) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let output = child
        .wait_with_output()
        .map_err(|error| FetchError::Failed(format!("curl が終わりません：{error}")))?;
    if !output.status.success() {
        // 63：受け取る大きさが --max-filesize を超えた
        if output.status.code() == Some(63) {
            return Err(FetchError::TooLarge);
        }
        return Err(FetchError::Failed(crate::session::curl_failure(
            "画像を取得できません",
            output.status.code(),
            &String::from_utf8_lossy(&output.stderr),
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "atcoder-studio-images-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn id() -> ProblemId {
        ProblemId::new("abc999", "abc999_b").unwrap()
    }

    #[test]
    fn accepts_atcoder_image_urls() {
        let url = parse_url("https://img.atcoder.jp/abc999/0123abcdef_X-y.png").unwrap();
        assert_eq!(url.url, "https://img.atcoder.jp/abc999/0123abcdef_X-y.png");
        assert_eq!(url.name, "0123abcdef_X-y.png");
        // 途中の部分は 0 個以上（F7 の 4）
        assert_eq!(
            parse_url("https://img.atcoder.jp/a.gif").unwrap().name,
            "a.gif"
        );
        assert_eq!(
            parse_url("https://img.atcoder.jp/a/b-c/d_e/f.webp")
                .unwrap()
                .name,
            "f.webp"
        );
        for ext in ["png", "jpg", "jpeg", "gif", "webp"] {
            assert!(parse_url(&format!("https://img.atcoder.jp/x/y.{ext}")).is_some());
        }
        // 100 文字までの名前・予約された名前に似ているだけの名前は通す
        let long = "a".repeat(100);
        assert!(parse_url(&format!("https://img.atcoder.jp/{long}.png")).is_some());
        for name in ["console", "com10", "lpt0x", "nul_", "auxx"] {
            assert!(
                parse_url(&format!("https://img.atcoder.jp/x/{name}.png")).is_some(),
                "{name}"
            );
        }
    }

    #[test]
    fn refuses_other_urls() {
        let long = "a".repeat(101);
        let refused = [
            "http://img.atcoder.jp/a.png",
            "HTTPS://img.atcoder.jp/a.png",
            "https://IMG.atcoder.jp/a.png",
            "//img.atcoder.jp/a.png",
            "https://img.atcoder.jp.example.com/a.png",
            "https://img.atcoder.jp@example.com/a.png",
            "https://img.atcoder.jp:443/a.png",
            "https://atcoder.jp/img/a.png",
            "https://example.com/img.atcoder.jp/a.png",
            " https://img.atcoder.jp/a.png",
            "https://img.atcoder.jp/a.png ",
            "https://img.atcoder.jp/a.png?x=1",
            "https://img.atcoder.jp/a.png#x",
            "https://img.atcoder.jp/a%2Eb.png",
            "https://img.atcoder.jp/../a.png",
            "https://img.atcoder.jp/x/../a.png",
            "https://img.atcoder.jp/x//a.png",
            "https://img.atcoder.jp//a.png",
            "https://img.atcoder.jp/x\\a.png",
            "https://img.atcoder.jp/x:y/a.png",
            "https://img.atcoder.jp/",
            "https://img.atcoder.jp/x/",
            "https://img.atcoder.jp/.png",
            "https://img.atcoder.jp/a.b.png",
            "https://img.atcoder.jp/a.PNG",
            "https://img.atcoder.jp/a.Jpg",
            "https://img.atcoder.jp/a.svg",
            "https://img.atcoder.jp/a.html",
            "https://img.atcoder.jp/a",
            "https://img.atcoder.jp/あ.png",
            "https://img.atcoder.jp/a b.png",
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
            "",
        ];
        for src in refused {
            assert_eq!(parse_url(src), None, "{src}");
        }
        assert_eq!(
            parse_url(&format!("https://img.atcoder.jp/{long}.png")),
            None
        );
        assert_eq!(
            parse_url(&format!("https://img.atcoder.jp/{long}/a.png")),
            None
        );
        // Windows で使えない名前は、大文字・小文字を問わず断る（OS に依らない所で。F7 の 4）
        for name in [
            "con", "CON", "Prn", "aux", "nul", "NUL", "com1", "COM9", "lpt1", "Lpt9",
        ] {
            assert_eq!(
                parse_url(&format!("https://img.atcoder.jp/x/{name}.png")),
                None,
                "{name}"
            );
        }
    }

    #[test]
    fn tells_image_types_from_the_first_bytes() {
        assert_eq!(image_type(PNG), Some("image/png"));
        assert_eq!(image_type(JPEG), Some("image/jpeg"));
        assert_eq!(image_type(GIF), Some("image/gif"));
        assert_eq!(image_type(b"GIF87a\x01\0"), Some("image/gif"));
        assert_eq!(image_type(WEBP), Some("image/webp"));
        for bytes in [
            &b""[..],
            b"\x89PNG",
            b"\xff\xd8",
            b"GIF88a\x01\0",
            b"RIFF\x24\0\0\0WAVEfmt ",
            b"RIFF\x24\0\0\0WEB",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
            b"<!DOCTYPE html><html></html>",
            b"BM\0\0",
        ] {
            assert_eq!(image_type(bytes), None, "{bytes:?}");
        }
    }

    #[test]
    fn encodes_base64() {
        // RFC 4648 の 10 章の例
        for (input, output) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), output, "{input}");
        }
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
        assert_eq!(base64(&[0, 0, 0]), "AAAA");
        assert_eq!(
            data_url(GIF).unwrap(),
            format!("data:image/gif;base64,{}", base64(GIF))
        );
        assert_eq!(data_url(b"<svg></svg>"), None);
    }

    #[test]
    fn cleans_alt_and_width() {
        assert_eq!(clean_alt(None), "");
        assert_eq!(clean_alt(Some("  図 1\n\tの\u{7}説明 ")), "図 1 の 説明");
        let long = "あ".repeat(250);
        assert_eq!(clean_alt(Some(&long)).chars().count(), 200);
        // 文字は置き換えずに返す（画面は DOM の API で alt に入れるので、HTML としては読まれない）
        assert_eq!(clean_alt(Some("<b>\"x\"</b>")), "<b>\"x\"</b>");

        assert_eq!(clean_width(None), None);
        for (raw, width) in [
            ("300", Some(300)),
            ("1", Some(1)),
            ("2000", Some(2000)),
            (" 300 ", Some(300)),
            ("0", None),
            ("2001", None),
            ("99999", None),
            ("300px", None),
            ("-1", None),
            ("+3", None),
            ("1e3", None),
            ("30.5", None),
            ("50%", None),
            ("", None),
            ("３００", None),
        ] {
            assert_eq!(clean_width(Some(raw)), width, "{raw}");
        }
    }

    fn url(n: usize) -> String {
        format!("https://img.atcoder.jp/abc999/img{n}.png")
    }

    #[test]
    fn plans_up_to_twenty_images_in_order() {
        let mut plan = Plan::default();
        for n in 1..=20 {
            assert_eq!(plan.admit(Some(&url(n)), None, None), Some(n - 1));
        }
        // 21 枚目からは取得しない（F7 の 5・6）
        assert_eq!(plan.admit(Some(&url(21)), None, None), None);
        assert_eq!(plan.admit(Some(&url(22)), None, None), None);
        assert_eq!(plan.images.len(), 20);
        // すでにある URL は、20 枚のあとでも同じ画像として出す（数えない。F7 の 6）
        assert_eq!(
            plan.admit(Some(&url(3)), Some("again"), Some("50")),
            Some(20)
        );
        assert_eq!(
            plan.slots[20],
            Slot {
                image: 2,
                alt: "again".to_string(),
                width: Some(50)
            }
        );
        assert_eq!(plan.images.len(), 20);
    }

    #[test]
    fn plans_without_counting_refused_or_clashing_images() {
        let mut plan = Plan::default();
        // 形に合わないもの・src がないものは数えない
        assert_eq!(plan.admit(None, None, None), None);
        assert_eq!(
            plan.admit(Some("https://example.com/a.png"), None, None),
            None
        );
        assert_eq!(
            plan.admit(Some("https://img.atcoder.jp/x/con.png"), None, None),
            None
        );
        assert_eq!(
            plan.admit(
                Some("https://img.atcoder.jp/x/Fig.png"),
                Some("図"),
                Some("300")
            ),
            Some(0)
        );
        // 大文字と小文字だけが違う名前・途中の部分だけが違う同じ名前は、2 つ目から取得しない（F7 の 4）
        assert_eq!(
            plan.admit(Some("https://img.atcoder.jp/x/fig.png"), None, None),
            None
        );
        assert_eq!(
            plan.admit(Some("https://img.atcoder.jp/y/Fig.png"), None, None),
            None
        );
        // 同じ URL は取得 1 回で、目印は 2 つ（F7 の 6）
        assert_eq!(
            plan.admit(Some("https://img.atcoder.jp/x/Fig.png"), None, None),
            Some(1)
        );
        assert_eq!(plan.images.len(), 1);
        assert_eq!(plan.slots.len(), 2);
        assert_eq!(plan.slots[0].alt, "図");
        assert_eq!(plan.slots[0].width, Some(300));
        assert_eq!(plan.slots[1].image, 0);
        // 数えていないので、あと 19 枚取得できる
        for n in 1..=19 {
            assert!(plan.admit(Some(&url(n)), None, None).is_some());
        }
        assert_eq!(plan.admit(Some(&url(20)), None, None), None);
    }

    fn plan_of(urls: &[String]) -> Plan {
        let mut plan = Plan::default();
        for url in urls {
            plan.admit(Some(url), None, None).unwrap();
        }
        plan
    }

    #[test]
    fn fetches_once_saves_and_reuses_saved_images() {
        let dir = temp_dir("reuse");
        let calls = RefCell::new(Vec::new());
        let fetch = |url: &str| -> Result<Vec<u8>, FetchError> {
            calls.borrow_mut().push(url.to_string());
            Ok(if url.ends_with("img1.png") {
                PNG.to_vec()
            } else {
                GIF.to_vec()
            })
        };
        // 同じ URL が 2 回出ても、取得は 1 回で、両方に出す（F7 の 6）
        let plan = plan_of(&[url(1), url(2), url(1)]);
        let views = load_images(&dir, &id(), &plan, &fetch);
        assert_eq!(calls.borrow().as_slice(), [url(1), url(2)]);
        assert_eq!(views.len(), 3);
        assert_eq!(views[0].src, data_url(PNG));
        assert_eq!(views[1].src, data_url(GIF));
        assert_eq!(views[2].src, data_url(PNG));
        let saved = dir.join("problems").join("abc999").join("images");
        assert_eq!(std::fs::read(saved.join("img1.png")).unwrap(), PNG);
        assert_eq!(std::fs::read(saved.join("img2.png")).unwrap(), GIF);
        // 2 回目は通信しない（AC23-02）
        let again = load_images(&dir, &id(), &plan, &fetch);
        assert_eq!(calls.borrow().len(), 2);
        assert_eq!(again, views);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stops_reading_after_a_network_failure() {
        let dir = temp_dir("stop");
        // 3 枚目は保存してある
        let saved = dir.join("problems").join("abc999").join("images");
        std::fs::create_dir_all(&saved).unwrap();
        std::fs::write(saved.join("img3.png"), JPEG).unwrap();
        let calls = RefCell::new(0);
        let fetch = |_: &str| -> Result<Vec<u8>, FetchError> {
            *calls.borrow_mut() += 1;
            Err(FetchError::Failed(
                "curl: (6) Could not resolve host".to_string(),
            ))
        };
        let plan = plan_of(&[url(1), url(2), url(3)]);
        let views = load_images(&dir, &id(), &plan, &fetch);
        // 1 枚目で失敗したら、2 枚目は読まない。保存してある 3 枚目は出す（F7 の 10・AC23-05）
        assert_eq!(*calls.borrow(), 1);
        assert_eq!(views[0].src, None);
        assert_eq!(views[1].src, None);
        assert_eq!(views[2].src, data_url(JPEG));
        assert!(!saved.join("img1.png").exists());
        // 覚えないので、次はまた読む
        load_images(&dir, &id(), &plan, &fetch);
        assert_eq!(*calls.borrow(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_large_or_non_image_content_without_saving() {
        let dir = temp_dir("refuse");
        let calls = RefCell::new(Vec::new());
        let fetch = |url: &str| -> Result<Vec<u8>, FetchError> {
            calls.borrow_mut().push(url.to_string());
            if url.ends_with("img1.png") {
                Err(FetchError::TooLarge)
            } else if url.ends_with("img2.png") {
                // 大きさの上限を 1 バイト超える（読む側の確かめ。F7 の 9）
                let mut bytes = PNG.to_vec();
                bytes.resize(MAX_IMAGE_BYTES + 1, 0);
                Ok(bytes)
            } else if url.ends_with("img3.png") {
                Ok(b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>1</script></svg>".to_vec())
            } else {
                // ちょうど上限の大きさは通す
                let mut bytes = WEBP.to_vec();
                bytes.resize(MAX_IMAGE_BYTES, 0);
                Ok(bytes)
            }
        };
        let plan = plan_of(&[url(1), url(2), url(3), url(4)]);
        let views = load_images(&dir, &id(), &plan, &fetch);
        // 通信の失敗ではないので、残りも読む
        assert_eq!(calls.borrow().len(), 4);
        assert_eq!(views[0].src, None);
        assert_eq!(views[1].src, None);
        assert_eq!(views[2].src, None);
        assert!(
            views[3]
                .src
                .as_deref()
                .is_some_and(|src| src.starts_with("data:image/webp;base64,UklGR"))
        );
        let saved = dir.join("problems").join("abc999").join("images");
        for n in 1..=3 {
            assert!(!saved.join(format!("img{n}.png")).exists(), "{n}");
        }
        assert!(saved.join("img4.png").exists());
        // 保存しなかったものは、次にまた読む
        load_images(&dir, &id(), &plan, &fetch);
        assert_eq!(calls.borrow().len(), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn does_not_use_saved_files_that_are_too_large_or_not_images() {
        let dir = temp_dir("saved");
        let saved = dir.join("problems").join("abc999").join("images");
        std::fs::create_dir_all(&saved).unwrap();
        let mut large = PNG.to_vec();
        large.resize(MAX_IMAGE_BYTES + 1, 0);
        std::fs::write(saved.join("img1.png"), &large).unwrap();
        std::fs::write(saved.join("img2.png"), b"<svg></svg>").unwrap();
        let calls = RefCell::new(0);
        let fetch = |_: &str| -> Result<Vec<u8>, FetchError> {
            *calls.borrow_mut() += 1;
            Ok(PNG.to_vec())
        };
        let plan = plan_of(&[url(1), url(2)]);
        let views = load_images(&dir, &id(), &plan, &fetch);
        // 保存してあるものが使えなければ取得し直して、置き換える
        assert_eq!(*calls.borrow(), 2);
        assert_eq!(views[0].src, data_url(PNG));
        assert_eq!(views[1].src, data_url(PNG));
        assert_eq!(std::fs::read(saved.join("img1.png")).unwrap(), PNG);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_alt_and_width_per_slot() {
        let dir = temp_dir("slots");
        let fetch = |_: &str| -> Result<Vec<u8>, FetchError> { Ok(PNG.to_vec()) };
        let mut plan = Plan::default();
        plan.admit(Some(&url(1)), Some("一つ目"), Some("300"));
        plan.admit(Some(&url(1)), Some("二つ目"), None);
        let views = load_images(&dir, &id(), &plan, &fetch);
        assert_eq!(
            views,
            vec![
                ImageView {
                    src: data_url(PNG),
                    alt: "一つ目".to_string(),
                    width: Some(300)
                },
                ImageView {
                    src: data_url(PNG),
                    alt: "二つ目".to_string(),
                    width: None
                },
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_up_to_the_limit() {
        assert_eq!(
            read_limited(&b"0123456789"[..], 10),
            Ok(b"0123456789".to_vec())
        );
        assert_eq!(
            read_limited(&b"0123456789A"[..], 10),
            Err(FetchError::TooLarge)
        );
        assert_eq!(read_limited(&b""[..], 10), Ok(Vec::new()));
    }

    #[test]
    fn passes_no_cookie_redirect_or_config_to_curl() {
        let args = curl_args("https://img.atcoder.jp/x/a.png");
        assert_eq!(args.last(), Some(&"https://img.atcoder.jp/x/a.png"));
        for refused in [
            "--location",
            "-L",
            "-b",
            "-c",
            "--cookie",
            "--cookie-jar",
            "-K",
            "--config",
            "-H",
            "--header",
            "-u",
            "--user",
            "-o",
            "--output",
        ] {
            assert!(!args.contains(&refused), "{refused}");
        }
        let after = |flag: &str| args[args.iter().position(|arg| *arg == flag).unwrap() + 1];
        assert_eq!(after("--proto"), "=https");
        assert_eq!(after("--max-filesize"), MAX_IMAGE_BYTES.to_string());
        assert_eq!(after("--max-time"), "20");
        assert!(args.contains(&"--fail"));
    }

    // Windows では、windows_curl_command（最初の引数が --disable で、手元の .curlrc を読まない）をそのまま使う（F7 の決めたことの e）
    #[cfg(windows)]
    #[test]
    fn uses_the_windows_curl_command_that_ignores_curlrc() {
        let curl = curl_command().unwrap();
        assert_eq!(
            curl.get_args().next().and_then(|arg| arg.to_str()),
            Some("--disable")
        );
        assert!(
            curl.get_program()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with("\\system32\\curl.exe")
        );
    }
}
