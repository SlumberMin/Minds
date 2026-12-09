//! Downloading the runtime on first launch, when none is installed.
//!
//! Every rule lives in `minds_runtime::download`; this module only decides where
//! the file goes and tells the renderer what happened.

use tauri::{AppHandle, Emitter, Manager};

/// Directory a downloaded runtime lives in, inside Minds' own data directory.
///
/// Never `~/.omp`: that is the runtime's state, and putting a binary there would
/// be pretending to be its installer.
fn runtime_directory(app: &AppHandle, version: &str) -> Result<std::path::PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    Ok(base.join("runtimes").join(version))
}

/// What a download attempt produced, for the caller to act on.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOutcome {
    /// Absolute path to the verified binary.
    pub path: String,
    pub version: String,
    pub bytes: u64,
    /// True when the file was already present and verified, so no transfer ran.
    pub reused: bool,
}

/// Download the pinned runtime version and verify it.
///
/// The version comes from `runtime.lock` rather than "latest": the vendored RPC
/// client is matched to a version range, and the service's latest has already
/// moved past it once.
#[tauri::command]
pub async fn download_runtime(app: AppHandle, version: String) -> Result<DownloadOutcome, String> {
    let directory = runtime_directory(&app, &version)?;
    let manifest =
        minds_runtime::download::fetch_manifest(&version).map_err(|error| error.to_string())?;

    // A previous attempt may already have produced the binary; verifying it again
    // is cheaper than 322 MB, and it is the only way to know it is intact.
    let existing = directory.join(&manifest.file_name);
    if existing.is_file() {
        match minds_runtime::download::sha256_file(&existing) {
            Ok(hash) if hash.eq_ignore_ascii_case(&manifest.sha256) => {
                // Announced to discovery before the answer goes back: this
                // window must see the runtime it just verified, without a
                // restart and without waiting for the next launch to register it.
                minds_runtime::set_downloaded_runtime(Some(existing.clone()));
                return Ok(DownloadOutcome {
                    path: existing.display().to_string(),
                    version: manifest.version,
                    bytes: manifest.size,
                    reused: true,
                });
            }
            // A corrupt leftover is removed rather than left to be picked up as
            // a runtime that "exists but will not start".
            _ => {
                let _ = std::fs::remove_file(&existing);
            }
        }
    }

    let _ = app.emit(
        "minds://runtime-download/started",
        serde_json::json!({ "version": manifest.version, "bytes": manifest.size }),
    );
    let path = minds_runtime::download::download(&manifest, &directory)
        .map_err(|error| error.to_string())?;
    let _ = app.emit(
        "minds://runtime-download/finished",
        serde_json::json!({ "version": manifest.version, "bytes": manifest.size }),
    );

    // The bytes are verified, so discovery may use them from here on. The
    // renderer still re-detects rather than trusting this: the download proved
    // the file's hash, not that the runtime answers.
    minds_runtime::set_downloaded_runtime(Some(path.clone()));

    Ok(DownloadOutcome {
        path: path.display().to_string(),
        version: manifest.version,
        bytes: manifest.size,
        reused: false,
    })
}

/// Where a downloaded runtime for `version` would live, whether or not it exists.
#[tauri::command]
pub fn downloaded_runtime_path(app: AppHandle, version: String) -> Option<String> {
    let directory = runtime_directory(&app, &version).ok()?;
    let manifest_name = if cfg!(windows) {
        "omp-windows-x64.exe"
    } else if cfg!(target_os = "macos") {
        "omp-macos"
    } else {
        "omp-linux"
    };
    let path = directory.join(manifest_name);
    path.is_file().then(|| path.display().to_string())
}

/// The version Minds pins, from `runtime.lock` at build time.
///
/// Compiled in rather than read at runtime: the lock file sits beside the source,
/// not beside the installed binary, and the two must agree or the client and the
/// runtime can drift apart without anyone noticing.
#[tauri::command]
pub fn pinned_runtime_version() -> String {
    // The lock file is included so an out-of-date binary cannot silently download
    // a version its RPC client was not matched against.
    const LOCK: &str = include_str!("../../../../../runtime.lock");
    let Ok(value) = serde_json::from_str::<serde_json::Value>(LOCK) else {
        return String::new();
    };
    value
        .get("omp")
        .and_then(|omp| omp.get("version"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string()
}
