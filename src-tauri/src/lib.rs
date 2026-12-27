// ローカル版（D-280）は、通信するモジュール・関数を #[cfg(feature = "online")] で外す。それらだけが使う、
// 通信しない補助の関数（読み取り・組み立て）はソースに残し、使われない警告だけを止める（通常版では今までどおり警告が出る）
#![cfg_attr(not(feature = "online"), allow(dead_code))]

mod app_files;
mod atcoder_problems;
#[cfg(feature = "online")]
mod browser;
mod commands;
mod compare;
mod complexity;
mod cpp;
mod cpp_expand;
mod debug;
#[cfg(feature = "online")]
mod discord;
mod gen_template;
mod history;
#[cfg(feature = "online")]
mod images;
mod input_cpp;
mod input_gen;
mod input_kp;
mod input_py;
mod interactive;
mod kp;
mod language;
mod library;
mod lsp;
mod menu;
#[cfg(feature = "online")]
mod notify;
mod pch;
mod problem;
mod problem_marks;
mod problem_times;
mod process;
mod profile;
mod py_bundle;
mod python;
mod random;
#[cfg(feature = "online")]
mod register;
#[cfg(feature = "online")]
mod reserve;
mod ruff;
mod run;
mod rust_bundle;
#[cfg(feature = "online")]
mod rust_check;
mod rust_expand;
mod rust_lex;
#[cfg(feature = "online")]
mod sanitize;
mod scaffold;
mod search;
#[cfg(feature = "online")]
mod session;
mod snippets;
mod sources;
#[cfg(feature = "online")]
mod standings;
mod storage;
#[cfg(feature = "online")]
mod submit;
mod toolchain;
mod trust;
#[cfg(feature = "online")]
mod virtual_contest;
mod workspace;

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

// 単一起動のロック（D-040）。プロセスが終わるまで持ち続ける。
// これを持たないプロセス（2 つ目の起動）は、IDE 専用のファイルを読み書きしない（commands::ensure_primary）
pub(crate) struct InstanceLock(#[allow(dead_code)] std::fs::File);

// 閉じる・終える前の保存の途中なら true（D-084）。保存の途中にもう一度閉じようとしたら、そのまま閉じる
#[derive(Default)]
pub struct Closing(pub AtomicBool);

// 閉じる・終える前に、フロントエンドに保存を頼む。フロントエンドは保存し終えたら finish_close を呼ぶ
fn request_close<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    let closing = app.state::<Closing>();
    if closing.0.swap(true, Ordering::SeqCst) {
        // すでに保存の途中（フロントエンドが応えないときなど）。そのまま閉じる
        return false;
    }
    let _ = app.emit("close-requested", ());
    true
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // 通信に関わるもの。ローカル版にはない（D-280）
    #[cfg(feature = "online")]
    let builder = builder
        // 通知（Phase 22 作業 2。D-235）。Rust 側だけで使い、WebView には権限を与えない
        .plugin(tauri_plugin_notification::init())
        .manage(session::SessionState::default())
        .manage(submit::SubmitState::default());
    builder
        // フォルダ選択の画面を Rust 側から開くために使う。WebView には dialog の権限を与えない（capability に入れない）
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::Workspace::default())
        .manage(Closing::default())
        .manage(run::RunControl::default())
        .manage(lsp::LspControl::default())
        .manage(debug::DebugControl::default())
        .manage(scaffold::ScaffoldControl::default())
        .manage(commands::SettingsStamp::default())
        .manage(search::SearchControl::default())
        .manage(commands::SnippetsStamp::default())
        // メニュー（D-083）
        .menu(menu::build)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if id == menu::QUIT {
                if !request_close(app) {
                    app.exit(0);
                }
            } else if id == menu::OPEN_FOLDER
                || id == menu::CLOSE_TAB
                || id == menu::RESTART_RUST_ANALYZER
                || id == menu::OPEN_SETTINGS
            {
                let _ = app.emit("menu-command", id.to_string());
            }
        })
        // ウィンドウを閉じる前に保存する（D-084）。main の窓だけ（ログインの窓を閉じても IDE を終えない。D-148）
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
                && request_close(window.app_handle())
            {
                api.prevent_close();
            }
        })
        // 2 つ目の起動なら知らせて終わる（D-040）
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            match storage::acquire_instance_lock(&dir) {
                Ok(Some(lock)) => {
                    app.manage(InstanceLock(lock));
                }
                Ok(None) => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    let handle = app.handle().clone();
                    let name = app.package_info().name.clone();
                    app.dialog()
                        .message(format!("{name} はすでに起動しています。"))
                        .title(name)
                        .kind(MessageDialogKind::Info)
                        .show(move |_| handle.exit(0));
                }
                Err(error) => return Err(error.into()),
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::open_workspace,
            commands::list_directory,
            commands::read_file,
            commands::write_file,
            commands::create_new_file,
            commands::rename_existing_file,
            commands::create_new_folder,
            commands::delete_file,
            commands::save_expected,
            commands::file_stamps,
            commands::ask_external_change,
            commands::load_app_state,
            commands::save_app_state,
            commands::ask_discard_changes,
            commands::trust_workspace,
            commands::search_workspace,
            commands::replace_in_workspace,
            commands::undo_replace,
            commands::reload_snippets,
            commands::import_vscode_snippets,
            commands::template_files,
            commands::open_templates_folder,
            commands::open_library_folder,
            commands::open_rust_library_folder,
            commands::rust_library_lines,
            commands::open_python_library_folder,
            commands::list_libraries,
            commands::plan_library_insert,
            commands::add_library_dependency,
            commands::copy_source,
            commands::kp_cpp_source,
            #[cfg(feature = "online")]
            commands::make_input,
            #[cfg(feature = "online")]
            commands::fill_cpp_input,
            #[cfg(feature = "online")]
            commands::fill_python_input,
            #[cfg(feature = "online")]
            commands::fill_kp_input,
            commands::reload_settings,
            commands::save_settings,
            commands::read_app_file,
            commands::write_app_file,
            commands::app_file_stamps,
            commands::finish_close,
            commands::cancel_close,
            commands::resolve_target,
            commands::start_run,
            commands::start_random,
            commands::start_complexity,
            commands::start_recording,
            commands::start_interactive,
            commands::stop_run,
            commands::start_debug,
            commands::debug_step,
            commands::debug_set_breakpoints,
            commands::debug_stack,
            commands::debug_scopes,
            commands::debug_variables,
            commands::debug_evaluate,
            commands::load_history,
            commands::clear_history,
            #[cfg(feature = "online")]
            commands::load_problem,
            #[cfg(feature = "online")]
            commands::load_problem_images,
            #[cfg(feature = "online")]
            commands::problem_difficulties,
            #[cfg(feature = "online")]
            commands::past_problems,
            commands::problem_marks,
            commands::set_problem_mark,
            commands::set_problem_retry,
            commands::retry_problems,
            commands::editorial_problems,
            commands::set_problem_memo,
            commands::memo_problems,
            commands::format_python,
            commands::problem_times,
            commands::set_problem_time,
            commands::reset_problem_time,
            commands::create_random_programs,
            commands::ask_restart_package,
            commands::restart_package,
            #[cfg(feature = "online")]
            commands::load_task_list,
            #[cfg(feature = "online")]
            commands::open_problem_page,
            #[cfg(feature = "online")]
            commands::open_editorial_page,
            commands::add_test_case,
            #[cfg(feature = "online")]
            commands::atcoder_login,
            #[cfg(feature = "online")]
            commands::atcoder_session,
            #[cfg(feature = "online")]
            commands::atcoder_logout,
            #[cfg(feature = "online")]
            commands::passed_sample_test,
            #[cfg(feature = "online")]
            commands::atcoder_submit,
            #[cfg(feature = "online")]
            commands::atcoder_submissions,
            #[cfg(feature = "online")]
            commands::contest_status,
            #[cfg(feature = "online")]
            commands::contest_standings,
            #[cfg(feature = "online")]
            commands::contest_period,
            #[cfg(feature = "online")]
            commands::watch_contest_start,
            #[cfg(feature = "online")]
            commands::update_discord,
            #[cfg(feature = "online")]
            commands::browser_place,
            #[cfg(feature = "online")]
            commands::browser_go,
            #[cfg(feature = "online")]
            commands::browser_act,
            #[cfg(feature = "online")]
            commands::browser_open_outside,
            #[cfg(feature = "online")]
            commands::atcoder_refresh_submission,
            #[cfg(feature = "online")]
            commands::open_submit_page,
            #[cfg(feature = "online")]
            commands::open_submission_page,
            #[cfg(feature = "online")]
            commands::create_problem_package,
            #[cfg(feature = "online")]
            commands::create_contest_packages,
            #[cfg(not(feature = "online"))]
            commands::create_local_contest,
            #[cfg(feature = "online")]
            commands::stop_scaffold,
            #[cfg(feature = "online")]
            commands::reserve_contest,
            #[cfg(feature = "online")]
            commands::cancel_reservation,
            #[cfg(feature = "online")]
            commands::register_rated,
            #[cfg(feature = "online")]
            commands::open_contest_page,
            #[cfg(feature = "online")]
            commands::virtual_state,
            #[cfg(feature = "online")]
            commands::start_virtual,
            #[cfg(feature = "online")]
            commands::finish_virtual,
            #[cfg(feature = "online")]
            commands::cancel_virtual,
            #[cfg(feature = "online")]
            commands::problem_choice,
            commands::package_problem,
            #[cfg(feature = "online")]
            commands::set_problem_choice,
            #[cfg(feature = "online")]
            commands::save_samples,
            commands::lsp_start,
            commands::lsp_send,
            commands::lsp_locate,
            commands::locate_source,
            commands::read_source,
            commands::lsp_stop
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            // アプリが終わるときは、実行中のビルド・プログラム・デバッグを止めてから終わる。
            // 利用者のプロセスは別のプロセスグループなので、IDE が終わっても残るため（D-095、AC2-12）。
            // デバッグも同じ止める印で止まる（D-146 2.10）
            if let tauri::RunEvent::Exit = event {
                app.state::<run::RunControl>().stop_and_wait();
                // rust-analyzer も止める（D-124）
                app.state::<lsp::LspControl>().stop();
            }
        });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    // `start` から `end` までの間を、1 行に 1 つずつの項目として読む
    fn items<'a>(text: &'a str, start: &str, end: &str) -> Vec<&'a str> {
        let from = text.find(start).expect(start) + start.len();
        let to = text[from..].find(end).expect(end) + from;
        text[from..to]
            .lines()
            .map(|line| line.trim().trim_end_matches(','))
            .filter(|line| !line.is_empty() && !line.starts_with("//"))
            .collect()
    }

    fn unique(list: Vec<String>, what: &str) -> BTreeSet<String> {
        let set: BTreeSet<String> = list.iter().cloned().collect();
        assert_eq!(set.len(), list.len(), "{what} に同じ名前が 2 つあります");
        set
    }

    // generate_handler! の項目を、コマンドの名前と、前の行の cfg（通常版だけなら Some(true)、ローカル版だけなら
    // Some(false)、どちらにもあるなら None）にする
    fn handlers() -> Vec<(String, Option<bool>)> {
        let mut only = None;
        let mut list = Vec::new();
        for item in items(include_str!("lib.rs"), "generate_handler![", "])") {
            if item == "#[cfg(feature = \"online\")]" {
                only = Some(true);
                continue;
            }
            if item == "#[cfg(not(feature = \"online\"))]" {
                only = Some(false);
                continue;
            }
            let name = item
                .strip_prefix("commands::")
                .unwrap_or_else(|| panic!("commands:: でない項目：{item}"));
            list.push((name.to_string(), only));
            only = None;
        }
        list
    }

    // build.rs の一覧（const の名前から）
    fn manifest(name: &str) -> Vec<String> {
        items(
            include_str!("../build.rs"),
            &format!("const {name}: &[&str] = &["),
            "];",
        )
        .into_iter()
        .map(|item| item.trim_matches('"').to_string())
        .collect()
    }

    fn allowed(capability: &str) -> Vec<String> {
        let capability: serde_json::Value = serde_json::from_str(capability).unwrap();
        capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|permission| permission.as_str()?.strip_prefix("allow-"))
            .map(|name| name.replace('-', "_"))
            .collect()
    }

    // 画面から呼ぶコマンドは、ここで登録し、`build.rs` の一覧と capability の許可にも足す（D-055）。
    // どれかが抜けると画面からの呼び出しが拒まれるので、3 つがそろっているかを確かめる（Phase 22 作業 1 の漏れ）。
    // 通常版とローカル版（D-280）の両方を、どちらのビルドのテストでも確かめる
    #[test]
    fn registered_commands_are_listed_and_allowed() {
        for (edition, with_online, capability) in [
            ("通常版", true, include_str!("../capabilities/default.json")),
            (
                "ローカル版",
                false,
                include_str!("../capabilities-local/default.json"),
            ),
        ] {
            let handler = unique(
                handlers()
                    .into_iter()
                    .filter(|(_, only)| only.is_none_or(|online| online == with_online))
                    .map(|(name, _)| name)
                    .collect(),
                "lib.rs の generate_handler!",
            );
            let mut listed = manifest("COMMANDS");
            listed.extend(manifest(if with_online {
                "ONLINE_COMMANDS"
            } else {
                "LOCAL_COMMANDS"
            }));
            let listed = unique(listed, "build.rs の一覧");
            let allowed = unique(allowed(capability), "capability の許可");
            assert!(handler.len() > 50, "読み方が違う：{handler:?}");
            let missing = |from: &BTreeSet<String>, to: &BTreeSet<String>| -> Vec<String> {
                from.difference(to).cloned().collect()
            };
            for (from, to, what) in [
                (&handler, &listed, "build.rs の一覧にない"),
                (&listed, &handler, "lib.rs で登録していない"),
                (&handler, &allowed, "capability で許可していない"),
                (
                    &allowed,
                    &handler,
                    "lib.rs で登録していない（許可だけある）",
                ),
            ] {
                assert_eq!(missing(from, to), Vec::<String>::new(), "{edition}：{what}");
            }
        }
    }
}
