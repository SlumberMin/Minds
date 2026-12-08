//! Skills page commands. Discovery and the ignore list both go through OMP's
//! official surface; the renderer only ever sees our own domain types.

use std::path::{Path, PathBuf};
use tauri::{Manager, State};

use minds_runtime_omp::{config_file, skills};
use minds_workspace::WorkspaceRegistry;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsRpcError {
    pub code: String,
    pub message: String,
}

impl From<skills::SkillsError> for SkillsRpcError {
    fn from(error: skills::SkillsError) -> Self {
        let code = match error {
            skills::SkillsError::NoRuntime(_) => "no-runtime",
            skills::SkillsError::Rejected(_) => "rejected",
            skills::SkillsError::Malformed(_) => "malformed",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

fn executable() -> Result<PathBuf, SkillsRpcError> {
    minds_runtime::locate()
        .map(|info| info.path)
        .ok_or_else(|| SkillsRpcError {
            code: "no-runtime".into(),
            message: "没有找到 OMP Runtime".into(),
        })
}

/// Resolve the workspace id to a path, falling back to the home directory when
/// no workspace is open. Skills are resolved in this directory just as a
/// session started there would be.
fn directory(
    app: &tauri::AppHandle,
    workspaces: &State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: Option<&str>,
) -> PathBuf {
    workspace_id
        .and_then(|id| {
            workspaces
                .lock()
                .ok()
                .and_then(|registry| registry.root(id).ok().map(Path::to_path_buf))
        })
        .or_else(|| app.path().home_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

#[tauri::command]
pub fn skills_snapshot(
    app: tauri::AppHandle,
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: Option<String>,
) -> Result<skills::SkillsSnapshot, SkillsRpcError> {
    let executable = executable()?;
    let cwd = directory(&app, &workspaces, workspace_id.as_deref());
    let ignored = config_file::config_directory()
        .map(|dir| skills::ignored_from(&config_file::user_values(&dir)))
        .unwrap_or_default();
    skills::snapshot(&executable, &cwd, ignored).map_err(SkillsRpcError::from)
}

/// Toggle one skill by updating the complete ignore list.
///
/// Sending the whole list rather than a delta keeps this idempotent and avoids
/// a read-modify-write race between two quick clicks in the UI.
#[tauri::command]
pub fn skills_set_ignored(names: Vec<String>) -> Result<(), SkillsRpcError> {
    let executable = executable()?;
    skills::set_ignored(&executable, &names).map_err(SkillsRpcError::from)
}
