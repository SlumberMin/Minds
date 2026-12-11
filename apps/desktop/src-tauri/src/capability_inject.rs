//! Capability injection (ADR-0030). The registry lives in
//! `<app_data>/capabilities.json`. Layer 1 (ready capabilities' policy) is
//! appended to the launch system prompt; Layer 2 (task-specific hints) is
//! prepended to the prompt as a host-tagged block, because OMP's
//! `--append-system-prompt` is fixed at launch. That block is labelled as
//! host guidance, never passed off as the system prompt (limitation recorded
//! in ADR-0030). Any failure injects nothing.

use std::path::PathBuf;
use std::sync::OnceLock;

use minds_capability::Registry;
use tauri::Manager;

static PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = PATH.set(dir.join("capabilities.json"));
    }
}

pub fn load() -> Registry {
    PATH.get()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[allow(dead_code)]
pub fn save(registry: &Registry) -> std::io::Result<()> {
    let Some(path) = PATH.get() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(registry).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

/// Layer 1 for the launch system prompt; empty when nothing is Ready.
pub fn policy_layer() -> String {
    minds_capability::compose_policy_layer(&load())
}

/// Layer 2: prepend hints for capabilities this prompt triggers.
pub fn with_hints(text: String) -> String {
    let (hints, ids) = minds_capability::task_hints(&load(), &text);
    if ids.is_empty() {
        return text;
    }
    crate::logging::info("capability", &format!("hints: {}", ids.join(",")));
    format!("{hints}\n\n{text}")
}
