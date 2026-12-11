//! Project preset checks (issue #10) — thin Tauri layer over
//! `minds-verification::checks` (Q4: logic sunk to a crate, commands stay
//! here). The renderer names a workspace and a check id, never a command
//! line: the host derives the command from files inside the workspace root,
//! so a renderer bug cannot run an arbitrary program.

use std::path::Path;
use std::time::Duration;

use minds_workspace::WorkspaceRegistry;
use tauri::State;

pub use minds_verification::checks::{CheckPreset, CheckResult};

const TIMEOUT: Duration = Duration::from_secs(600);

fn root_of(
    registry: &State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: &str,
) -> Result<std::path::PathBuf, String> {
    let registry = registry
        .lock()
        .map_err(|_| "workspace registry lock".to_string())?;
    registry
        .root(workspace_id)
        .map(Path::to_path_buf)
        .map_err(|_| "no such workspace".to_string())
}

#[tauri::command]
pub fn list_project_checks(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
) -> Result<Vec<CheckPreset>, String> {
    Ok(minds_verification::checks::presets_for(&root_of(
        &registry,
        &workspace_id,
    )?))
}

#[tauri::command]
pub async fn run_project_check(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    check_id: String,
) -> Result<CheckResult, String> {
    let root = root_of(&registry, &workspace_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        minds_verification::checks::run_by_id(&root, &check_id, TIMEOUT)
    })
    .await
    .map_err(|error| error.to_string())?
}
