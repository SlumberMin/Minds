//! Workspace commands: register a directory, list it, read a file.
//!
//! The renderer only ever sees workspace ids and workspace-relative paths; the
//! absolute root stays in `minds_workspace` behind this command surface
//! (migration plan 3.1, "no-path read model").

use tauri::State;

use minds_workspace::{DirListing, Workspace, WorkspaceError, WorkspaceRegistry};

/// Errors cross the IPC boundary as `{ code, message }` so the UI can branch on
/// the code instead of matching on prose.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRpcError {
    pub code: String,
    pub message: String,
}

impl From<WorkspaceError> for WorkspaceRpcError {
    fn from(error: WorkspaceError) -> Self {
        let code = match error {
            WorkspaceError::UnknownWorkspace => "unknown-workspace",
            WorkspaceError::EscapesWorkspace { .. } => "path-escapes",
            WorkspaceError::InvalidPath { .. } => "invalid-path",
            WorkspaceError::TooManyEntries { .. } => "too-many-entries",
            WorkspaceError::Io(_) => "io",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

/// A workspace as the renderer sees it: id and display name, never a path.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDto {
    pub id: String,
    pub name: String,
}

impl From<Workspace> for WorkspaceDto {
    fn from(workspace: Workspace) -> Self {
        Self {
            id: workspace.id,
            name: workspace.name,
        }
    }
}

/// Register a directory as a workspace. Returns the opaque handle.
#[tauri::command]
pub fn add_workspace(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    path: String,
) -> Result<WorkspaceDto, WorkspaceRpcError> {
    let mut registry = registry.lock().expect("workspace registry lock");
    let workspace = registry.add(std::path::Path::new(&path))?;
    Ok(workspace.into())
}

#[tauri::command]
pub fn list_workspaces(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
) -> Vec<WorkspaceDto> {
    let registry = registry.lock().expect("workspace registry lock");
    registry.list().into_iter().map(WorkspaceDto::from).collect()
}

/// List one directory of a workspace.
#[tauri::command]
pub fn list_workspace_dir(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
) -> Result<DirListing, WorkspaceRpcError> {
    let registry = registry.lock().expect("workspace registry lock");
    Ok(registry.list_dir(&workspace_id, &path)?)
}

/// Read a file's text. The size limit lives in the domain crate, not here, so
/// it cannot be bypassed by another caller.
#[tauri::command]
pub fn read_workspace_file(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
) -> Result<String, WorkspaceRpcError> {
    const MAX_READ_BYTES: u64 = 2 * 1024 * 1024;
    let registry = registry.lock().expect("workspace registry lock");
    Ok(registry.read_file(&workspace_id, &path, MAX_READ_BYTES)?)
}
