//! Minds desktop shell — thin assembly only.
//!
//! Domain logic lives in the `crates/*` workspace members (see
//! `docs/architecture/README.md`); this crate wires them to Tauri: windows,
//! commands, events. Commands live in `commands/` and must stay this small.

mod commands;
mod session;

pub fn run() {
    tauri::Builder::default()
        .manage(session::SessionManager::new())
        .manage(std::sync::Mutex::new(minds_workspace::WorkspaceRegistry::new()))
        .invoke_handler(tauri::generate_handler![
            commands::runtime::detect_runtime,
            commands::session::list_runtimes,
            commands::session::open_session,
            commands::session::submit_command,
            commands::session::ack_batch,
            commands::session::close_session,
            commands::session::list_open_sessions,
            commands::session::list_sessions,
            commands::workspace::add_workspace,
            commands::workspace::list_workspaces,
            commands::workspace::list_workspace_dir,
            commands::workspace::read_workspace_file
        ])
        .run(tauri::generate_context!())
        .expect("Minds failed to start");
}
