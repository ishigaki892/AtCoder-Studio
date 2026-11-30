// 通知（Phase 22。元の版の D-235・D-239。docs/windows-features-plan.md 5 章）。
// 出すのは Tauri の公式の tauri-plugin-notification で、Rust 側からだけ使う（画面〔WebView〕からは使わないので、権限は足さない）。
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

// 通知を出す。画面の処理を止めないよう、別のスレッドから出す。出せなかったときは何もしない
// （許可されていないかどうかは、IDE からは分からない）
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
    fn test_message_names_the_app() {
        let message = test_message();
        assert!(message.title.contains("AtCoder Studio"));
        assert!(message.body.contains("判定"));
        assert!(message.body.contains("コンテストの開始"));
    }
}
