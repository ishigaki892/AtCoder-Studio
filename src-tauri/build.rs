// アプリ独自のコマンドを列挙し、capability で許可したものだけを呼べるようにする（D-055）。
// 通常版にもローカル版にもあるコマンド
const COMMANDS: &[&str] = &[
    "open_workspace",
    "list_directory",
    "read_file",
    "write_file",
    "create_new_file",
    "rename_existing_file",
    "create_new_folder",
    "delete_file",
    "save_expected",
    "file_stamps",
    "ask_external_change",
    "load_app_state",
    "save_app_state",
    "ask_discard_changes",
    "trust_workspace",
    "search_workspace",
    "replace_in_workspace",
    "undo_replace",
    "reload_snippets",
    "import_vscode_snippets",
    "template_files",
    "open_templates_folder",
    "open_library_folder",
    "open_rust_library_folder",
    "rust_library_lines",
    "open_python_library_folder",
    "list_libraries",
    "plan_library_insert",
    "add_library_dependency",
    "copy_source",
    "kp_cpp_source",
    "reload_settings",
    "save_settings",
    "read_app_file",
    "write_app_file",
    "app_file_stamps",
    "finish_close",
    "cancel_close",
    "resolve_target",
    "start_run",
    "start_random",
    "start_complexity",
    "start_recording",
    "start_interactive",
    "stop_run",
    "start_debug",
    "debug_step",
    "debug_set_breakpoints",
    "debug_stack",
    "debug_scopes",
    "debug_variables",
    "debug_evaluate",
    "load_history",
    "clear_history",
    "problem_marks",
    "set_problem_mark",
    "set_problem_retry",
    "retry_problems",
    "editorial_problems",
    "set_problem_memo",
    "memo_problems",
    "format_python",
    "problem_times",
    "set_problem_time",
    "reset_problem_time",
    "create_random_programs",
    "ask_restart_package",
    "restart_package",
    "add_test_case",
    "package_problem",
    "lsp_start",
    "lsp_send",
    "lsp_locate",
    "locate_source",
    "read_source",
    "lsp_stop",
];

// AtCoder・AtCoder Problems との通信に関わるので、通常版（feature の online）だけにあるコマンド（D-280）
const ONLINE_COMMANDS: &[&str] = &[
    "make_input",
    "fill_cpp_input",
    "fill_python_input",
    "fill_kp_input",
    "load_problem",
    "load_problem_images",
    "problem_difficulties",
    "past_problems",
    "reserve_contest",
    "cancel_reservation",
    "register_rated",
    "open_contest_page",
    "virtual_state",
    "start_virtual",
    "finish_virtual",
    "cancel_virtual",
    "load_task_list",
    "open_problem_page",
    "open_editorial_page",
    "atcoder_login",
    "atcoder_session",
    "atcoder_logout",
    "passed_sample_test",
    "atcoder_submit",
    "atcoder_submissions",
    "contest_status",
    "contest_standings",
    "contest_period",
    "watch_contest_start",
    "update_discord",
    "browser_place",
    "browser_go",
    "browser_act",
    "browser_open_outside",
    "atcoder_refresh_submission",
    "open_submit_page",
    "open_submission_page",
    "create_problem_package",
    "create_contest_packages",
    "stop_scaffold",
    "problem_choice",
    "set_problem_choice",
    "save_samples",
];

// 通信の代わりに使うので、ローカル版だけにあるコマンド（D-281）
const LOCAL_COMMANDS: &[&str] = &["create_local_contest"];

fn main() {
    let online = std::env::var_os("CARGO_FEATURE_ONLINE").is_some();
    let mut commands = COMMANDS.to_vec();
    if online {
        commands.extend(ONLINE_COMMANDS);
    } else {
        commands.extend(LOCAL_COMMANDS);
    }
    // capability も分ける。ないコマンドの許可があるとビルドできないため
    let capabilities = if online {
        "./capabilities/**/*"
    } else {
        "./capabilities-local/**/*"
    };
    println!("cargo:rerun-if-changed=capabilities");
    println!("cargo:rerun-if-changed=capabilities-local");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .capabilities_path_pattern(capabilities)
            .app_manifest(tauri_build::AppManifest::new().commands(commands.leak())),
    )
    .expect("failed to run tauri-build");
}
