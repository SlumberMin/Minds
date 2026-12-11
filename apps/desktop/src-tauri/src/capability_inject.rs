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

/// Strict load for read-modify-write: a missing file is an empty registry,
/// but an unreadable or corrupt one is an error, so a save never overwrites
/// data it failed to read.
pub fn load_for_update() -> Result<Registry, String> {
    let Some(path) = PATH.get() else {
        return Ok(Registry::default());
    };
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("capabilities.json 无法解析，未做修改：{e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(e) => Err(format!("capabilities.json 无法读取，未做修改：{e}")),
    }
}

/// Atomic save: write a sibling temp file, then rename over the target.
pub fn save(registry: &Registry) -> std::io::Result<()> {
    let Some(path) = PATH.get() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(registry).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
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
