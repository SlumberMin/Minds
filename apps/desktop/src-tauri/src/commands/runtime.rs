use serde::Serialize;

/// Mirror of `RuntimeInfoDto` in `apps/desktop/src/bridge/runtime.ts`.
/// Keep the two in sync (a contract test lands with Phase 1).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfoDto {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub source: Option<String>,
    pub raw_output: Option<String>,
}

/// Locate the OMP runtime and report its identity.
///
/// `async` so the probe runs off the main thread: `locate` spawns
/// `omp --version`, which takes about 0.6 s because it boots a whole Node
/// runtime. A sync command would block the thread that drives the window for
/// that long, which is visible as a stalled first paint.
#[tauri::command]
pub async fn detect_runtime() -> RuntimeInfoDto {
    match minds_runtime::locate() {
        Some(info) => RuntimeInfoDto {
            available: true,
            path: Some(info.path.display().to_string()),
            version: info.version.map(|v| v.raw),
            source: Some(info.source.as_str().to_string()),
            raw_output: info.raw_output,
        },
        None => RuntimeInfoDto {
            available: false,
            path: None,
            version: None,
            source: None,
            raw_output: None,
        },
    }
}

/// Where the local log is, for a "diagnostics" action.
///
/// Returned rather than opened: the renderer decides how to present it, and the
/// shell stays free of UI policy.
#[tauri::command]
pub fn diagnostics_path() -> Option<String> {
    crate::logging::log_path().map(|path| path.display().to_string())
}

/// Note a renderer-side failure in the same log.
///
/// The renderer cannot write files, and a crash there is exactly what a bug
/// report needs; keeping one log for both sides means the timeline is in one
/// place instead of two.
#[tauri::command]
pub fn log_from_renderer(level: String, scope: String, message: String) {
    match level.as_str() {
        "error" => crate::logging::error(&scope, &message),
        "warn" => crate::logging::warn(&scope, &message),
        _ => crate::logging::info(&scope, &message),
    }
}

/// The window material this session got.
///
/// The renderer marks `<html>` with a class only when this says `native`, so a
/// platform without a material keeps an opaque body instead of showing the
/// desktop through it.
#[tauri::command]
pub fn window_material() -> Option<crate::material::MaterialInfo> {
    // Re-querying would re-apply the material; the startup decision is recorded
    // once and that is what callers get.
    crate::material::current()
}
