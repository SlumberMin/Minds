//! Minds desktop shell — thin assembly only.
//!
//! Domain logic lives in the `crates/*` workspace members (see
//! `docs/architecture/README.md`); this crate wires them to Tauri: windows,
//! commands, events. Commands live in `commands/` and must stay this small.

mod commands;
mod logging;
mod material;
mod session;
mod settings;
mod warm_runtime;

use tauri::Manager;

pub fn run() {
    // Warm discovery while the window is still being created. The probe spawns
    // `omp --version`, which costs about 0.6 s because it boots Node; doing it
    // here rather than on the first command keeps that latency off the path
    // that the renderer waits on when it opens a conversation.
    std::thread::Builder::new()
        .name("omp-warmup".into())
        .spawn(|| {
            let _ = minds_runtime::locate();
        })
        .ok();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Start logging before anything else, so a failure during startup is
            // in the file rather than only on a screen nobody can read later.
            if let Ok(directory) = app.path().app_data_dir() {
                logging::init(&directory);
            }
            logging::info(
                "app",
                &format!(
                    "OMP {}",
                    minds_runtime::locate()
                        .map(|info| {
                            let version = info
                                .version
                                .map(|version| format!(" v{version}"))
                                .unwrap_or_default();
                            format!("{}{version}", info.path.display())
                        })
                        .unwrap_or_else(|| "not found".to_string())
                ),
            );

            // Window material, where the OS has one. Best-effort: the design's
            // level B/C fallbacks are pure CSS and take over silently.
            if let Some(window) = app.get_webview_window("main") {
                let info = material::remember(material::apply(&window));
                logging::info("window", &format!("material: {}", info.level));
            }

            // Start a runtime now, so the first session opens without waiting for
            // Node to boot. The process is launched session-less and moved onto
            // whichever session the user opens first.
            app.manage(commands::session::warm_omp());

            // Fetch the settings schema in the background: it costs ~750 ms
            // (it boots Node), and the settings page must open instantly.
            std::thread::spawn(|| {
                let _ = minds_runtime_omp::settings::list(
                    &minds_runtime::locate()
                        .map(|info| info.path)
                        .unwrap_or_default(),
                );
            });

            // Reopen the folders from the previous run. Restoring before the
            // first `list_workspaces` is what makes the workspace view show
            // something instead of asking for a directory again.
            let directory = app.path().app_config_dir().ok();
            let saved = directory
                .as_deref()
                .map(settings::ShellSettings::load)
                .unwrap_or_default();
            let registry = app.state::<std::sync::Mutex<minds_workspace::WorkspaceRegistry>>();
            if let Ok(mut registry) = registry.lock() {
                registry.restore(&saved.workspace_roots());
            }
            Ok(())
        })
        .manage(session::SessionManager::new())
        .manage(std::sync::Mutex::new(Vec::<minds_runtime_omp::settings::SettingEntry>::new()))
        .manage(std::sync::Mutex::new(minds_workspace::WorkspaceRegistry::new()))
        .manage(std::sync::Mutex::new(minds_terminal::TerminalRegistry::new()))
        .invoke_handler(tauri::generate_handler![
            commands::runtime::detect_runtime,
            commands::runtime::diagnostics_path,
            commands::runtime::log_from_renderer,
            commands::runtime::window_material,
            commands::runtime::diagnostics_report,
            commands::runtime::save_diagnostics,
            commands::session::list_runtimes,
            commands::session::open_session,
            commands::session::submit_command,
            commands::session::ack_batch,
            commands::session::close_session,
            commands::session::list_open_sessions,
            commands::session::list_sessions,
            commands::session::read_session_history,
            commands::session::session_tree,
            commands::session::navigate_tree,
            commands::session::fork_session,
            commands::session::rename_session,
            commands::session::search_sessions,
            commands::workspace::add_workspace,
            commands::workspace::list_workspaces,
            commands::workspace::list_workspace_dir,
            commands::workspace::read_workspace_file,
            commands::workspace::write_workspace_file,
            commands::workspace::list_checkpoints,
            commands::workspace::restore_checkpoint,
            commands::git::git_status,
            commands::git::git_worktrees,
            commands::git::git_diff,
            commands::settings::settings_snapshot,
            commands::settings::models_snapshot,
            commands::settings::warm_settings,
            commands::settings::set_setting,
            commands::settings::cache_settings,
            commands::settings::list_models,
            commands::settings::switch_model,
            commands::terminal::open_terminal,
            commands::terminal::write_terminal,
            commands::terminal::resize_terminal,
            commands::terminal::close_terminal
        ])
        .run(tauri::generate_context!())
        .expect("Minds failed to start");
}
