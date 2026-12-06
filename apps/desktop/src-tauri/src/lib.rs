//! Minds desktop shell — thin assembly only.
//!
//! Domain logic lives in the `crates/*` workspace members (see
//! `docs/architecture/README.md`); this crate wires them to Tauri: windows,
//! commands, events. Commands live in `commands/` and must stay this small.

mod commands;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::runtime::detect_runtime])
        .run(tauri::generate_context!())
        .expect("Minds failed to start");
}
