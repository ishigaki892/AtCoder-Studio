// 通知（Phase 22。元の版の D-235・D-239。docs/windows-features-plan.md 5 章）。Rust 側からだけ出す（画面〔WebView〕からは使わないので、権限は足さない）。
// - macOS：Tauri の公式の tauri-plugin-notification（元の版と同じ）
// - Windows：通知領域のアイコンの吹き出し（Shell_NotifyIconW）。プラグインは、インストーラーで入れていない exe では、
//   target\release の中なら「Windows PowerShell」の名前で出し、外では出せなかったため（CP3a・CP3b。5 章の決めたこと 1 の追記）
// - ほか（Linux など）：何もしない
// 通知の中身と、出すかどうかの決め方は、OS に依らない小さな関数にしてテストする
use crate::storage::NotifySettings;
use tauri::{AppHandle, Runtime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub body: String,
}

// 設定の画面で保存したとき、どちらかの通知をオフからオンにしたか（そのときだけテストの通知を出す。決めたこと 8）
pub fn turned_on(before: &NotifySettings, after: &NotifySettings) -> bool {
    (!before.judge && after.judge) || (!before.contest_start && after.contest_start)
}

// テストの通知の中身
pub fn test_message() -> Message {
    Message {
        title: "AtCoder Studio の通知のテスト".to_string(),
        body: "判定・コンテストの開始は、このように知らせます（IDE の窓が手前にないときだけ）"
            .to_string(),
    }
}

// Windows の吹き出し（NOTIFYICONDATAW）の題と本文に入る、UTF-16 の数（終わりの 0 を除く）。
// szInfoTitle は 64、szInfo は 256 の WCHAR（終わりの 0 を含む）
pub const TITLE_UNITS: usize = 63;
pub const BODY_UNITS: usize = 255;

// text を UTF-16 にして、max_units 個までに切る（終わりの 0 は付けない）。サロゲートの対（絵文字など）は途中で割らず、入らなければ落とす
pub fn utf16_truncate(text: &str, max_units: usize) -> Vec<u16> {
    let mut units = Vec::new();
    let mut buffer = [0u16; 2];
    for c in text.chars() {
        let encoded = c.encode_utf16(&mut buffer);
        if units.len() + encoded.len() > max_units {
            break;
        }
        units.extend_from_slice(encoded);
    }
    units
}

// 通知を出す。画面の処理を止めないよう、別のスレッドから出す。出せなかったときは何もしない
// （許可されていないかどうかは、IDE からは分からない）
#[cfg(target_os = "macos")]
pub fn show<R: Runtime>(app: &AppHandle<R>, message: Message) {
    let app = app.clone();
    std::thread::spawn(move || {
        use tauri_plugin_notification::NotificationExt;
        let _ = app
            .notification()
            .builder()
            .title(message.title)
            .body(message.body)
            .show();
    });
}

// Windows：メインの窓の通知領域のアイコンから吹き出しを出す
#[cfg(windows)]
pub fn show<R: Runtime>(app: &AppHandle<R>, message: Message) {
    use tauri::Manager;
    let Some(hwnd) = app
        .get_webview_window("main")
        .and_then(|window| window.hwnd().ok())
    else {
        return;
    };
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || balloon::show(hwnd, &message.title, &message.body));
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn show<R: Runtime>(app: &AppHandle<R>, message: Message) {
    let _ = (app, message);
}

// アプリを終えるときに、通知領域のアイコンを消す（Windows。残すと、マウスを乗せるまで消えないため）
#[cfg(windows)]
pub fn remove_icon() {
    balloon::remove();
}

#[cfg(windows)]
mod balloon {
    use super::{BODY_UNITS, TITLE_UNITS, utf16_truncate};
    use std::sync::{Mutex, MutexGuard};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_TIP, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HICON, ICON_BIG, ICON_SMALL, IDI_APPLICATION, LoadIconW, SMTO_ABORTIFHUNG,
        SendMessageTimeoutW, WM_GETICON,
    };

    // このアプリの通知領域のアイコンの番号（窓ごとに決める数。1 つだけ使う）
    const ICON_ID: u32 = 22;
    // 最後の通知から、アイコンを消すまでの秒数
    const SHOW_SECONDS: u64 = 10;
    // 通知領域のアイコンに、マウスを乗せたときの文（szTip は 128 の WCHAR）
    const TIP: &str = "AtCoder Studio";

    // アイコンを出しているか。generation は通知のたびに進め、消す前に、あとから別の通知が出ていないかを見る
    struct Icon {
        hwnd: isize,
        generation: u64,
        visible: bool,
    }

    static ICON: Mutex<Icon> = Mutex::new(Icon {
        hwnd: 0,
        generation: 0,
        visible: false,
    });

    fn lock() -> MutexGuard<'static, Icon> {
        ICON.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn base(hwnd: isize) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd as HWND,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    // 欄は 0 で埋まっている。units は欄より 1 つ以上短い（終わりの 0 が残る）
    fn put(field: &mut [u16], units: &[u16]) {
        field[..units.len()].copy_from_slice(units);
    }

    // 窓のアイコン。なければ Windows の既定のアプリのアイコン
    fn window_icon(hwnd: isize) -> HICON {
        for kind in [ICON_SMALL, ICON_BIG] {
            let mut icon = 0usize;
            // SAFETY: hwnd は Tauri から受け取った窓。応えないときは 500 ミリ秒であきらめる
            let ok = unsafe {
                SendMessageTimeoutW(
                    hwnd as HWND,
                    WM_GETICON,
                    kind as usize,
                    0,
                    SMTO_ABORTIFHUNG,
                    500,
                    &mut icon,
                )
            };
            if ok != 0 && icon != 0 {
                return icon as HICON;
            }
        }
        // SAFETY: Windows の決まったアイコンを読むだけ
        unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
    }

    pub fn show(hwnd: isize, title: &str, body: &str) {
        let mut data = base(hwnd);
        data.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
        data.hIcon = window_icon(hwnd);
        data.dwInfoFlags = NIIF_USER;
        let tip_units = data.szTip.len() - 1;
        put(&mut data.szTip, &utf16_truncate(TIP, tip_units));
        put(&mut data.szInfoTitle, &utf16_truncate(title, TITLE_UNITS));
        put(&mut data.szInfo, &utf16_truncate(body, BODY_UNITS));
        let generation = {
            let mut icon = lock();
            // SAFETY: data は、大きさを cbSize に書いた NOTIFYICONDATAW
            let shown = (icon.visible
                && icon.hwnd == hwnd
                && unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } != 0)
                || unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0;
            if !shown {
                return;
            }
            icon.hwnd = hwnd;
            icon.visible = true;
            icon.generation += 1;
            icon.generation
        };
        std::thread::sleep(Duration::from_secs(SHOW_SECONDS));
        let mut icon = lock();
        if icon.visible && icon.generation == generation {
            delete(&mut icon);
        }
    }

    fn delete(icon: &mut Icon) {
        let data = base(icon.hwnd);
        // SAFETY: 足したときと同じ窓と番号で消す
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        icon.visible = false;
    }

    pub fn remove() {
        let mut icon = lock();
        if icon.visible {
            delete(&mut icon);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(judge: bool, contest_start: bool) -> NotifySettings {
        NotifySettings {
            judge,
            contest_start,
        }
    }

    #[test]
    fn tests_only_when_turned_on() {
        let off = settings(false, false);
        // オフからオンにした（どちらか・両方）
        assert!(turned_on(&off, &settings(true, false)));
        assert!(turned_on(&off, &settings(false, true)));
        assert!(turned_on(&off, &settings(true, true)));
        assert!(turned_on(&settings(true, false), &settings(true, true)));
        // 片方をオフにして、もう片方をオンにした
        assert!(turned_on(&settings(true, false), &settings(false, true)));
        // オンのまま・オフにした・オフのまま
        assert!(!turned_on(&off, &off));
        assert!(!turned_on(&settings(true, true), &settings(true, true)));
        assert!(!turned_on(&settings(true, true), &off));
        assert!(!turned_on(&settings(false, true), &settings(false, true)));
    }

    #[test]
    fn truncates_by_utf16_units_without_splitting_pairs() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        // 入るものはそのまま
        assert_eq!(utf16_truncate("", 63), Vec::<u16>::new());
        assert_eq!(utf16_truncate("AC：abc480_c", 63), units("AC：abc480_c"));
        let exact = "あ".repeat(TITLE_UNITS);
        assert_eq!(utf16_truncate(&exact, TITLE_UNITS), units(&exact));
        // 長いものは UTF-16 の数で切る（日本語の 1 字は 1 つ）
        let long = "い".repeat(BODY_UNITS + 10);
        assert_eq!(
            utf16_truncate(&long, BODY_UNITS),
            units(&"い".repeat(BODY_UNITS))
        );
        // 絵文字（サロゲートの対で 2 つ）は、境目にかかったら割らずに落とす
        let pair = format!("{}😀", "a".repeat(TITLE_UNITS - 1));
        assert_eq!(pair.encode_utf16().count(), TITLE_UNITS + 1);
        assert_eq!(
            utf16_truncate(&pair, TITLE_UNITS),
            units(&"a".repeat(TITLE_UNITS - 1))
        );
        // ちょうど入るなら残す
        let fits = format!("{}😀", "a".repeat(TITLE_UNITS - 2));
        assert_eq!(utf16_truncate(&fits, TITLE_UNITS), units(&fits));
        // 切ったあとに、対の片方だけが残っていない
        for text in [pair.as_str(), fits.as_str(), "😀😀😀"] {
            for max in 0..=TITLE_UNITS + 1 {
                let cut = utf16_truncate(text, max);
                assert!(cut.len() <= max);
                assert!(String::from_utf16(&cut).is_ok(), "{text} を {max} で切った");
            }
        }
        // テストの通知の題と本文は、どちらも切らずに入る
        let message = test_message();
        assert_eq!(
            utf16_truncate(&message.title, TITLE_UNITS),
            units(&message.title)
        );
        assert_eq!(
            utf16_truncate(&message.body, BODY_UNITS),
            units(&message.body)
        );
    }

    #[test]
    fn test_message_names_the_app() {
        let message = test_message();
        assert!(message.title.contains("AtCoder Studio"));
        assert!(message.body.contains("判定"));
        assert!(message.body.contains("コンテストの開始"));
    }
}
