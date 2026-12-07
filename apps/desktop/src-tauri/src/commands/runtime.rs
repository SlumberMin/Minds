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
