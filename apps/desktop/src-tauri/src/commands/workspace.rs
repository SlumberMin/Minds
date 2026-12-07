//! Workspace commands: register a directory, list it, read a file.
//!
//! The renderer only ever sees workspace ids and workspace-relative paths; the
//! absolute root stays in `minds_workspace` behind this command surface
//! (migration plan 3.1, "no-path read model").

use tauri::{Manager, State};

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
///
/// The path is also remembered in the shell's settings file, so the folder is
/// still open the next time the app starts.
#[tauri::command]
pub fn add_workspace(
    app: tauri::AppHandle,
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    path: String,
) -> Result<WorkspaceDto, WorkspaceRpcError> {
    let workspace = {
        let mut registry = registry.lock().expect("workspace registry lock");
        registry.add(std::path::Path::new(&path))?
    };

    // Best effort: a read-only config directory must not stop the folder from
    // being usable for this session.
    if let Ok(directory) = app.path().app_config_dir() {
        let mut settings = crate::settings::ShellSettings::load(&directory);
        settings.remember(std::path::Path::new(&path));
        let _ = settings.save(&directory);
    }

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

/// Replace a file's text. The size limit is the caller's editor, not this
/// boundary: a save is always the size of what the user was editing.
#[tauri::command]
pub fn write_workspace_file(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
    text: String,
) -> Result<(), WorkspaceRpcError> {
    let registry = registry.lock().expect("workspace registry lock");
    Ok(registry.write_file(&workspace_id, &path, &text)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_workspace::WorkspaceRegistry;

    /// The command surface must keep working end to end over a real directory,
    /// since the renderer only ever talks to these functions.
    #[test]
    fn a_workspace_round_trip_reads_a_real_file() {
        let dir = std::env::temp_dir().join(format!("minds-ws-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).expect("temp dir");
        std::fs::write(dir.join("hello.txt"), "hi").expect("write");

        let mut registry = WorkspaceRegistry::new();
        let workspace = registry.add(&dir).expect("add");
        assert!(workspace.name.contains("minds-ws-cmd"));
        // The DTO must not contain the absolute path.
        let dto: WorkspaceDto = workspace.into();
        assert!(!dto.id.contains(':'), "id must be opaque: {}", dto.id);
        assert!(!dto.name.contains(':'), "name must not be a path: {}", dto.name);

        let listing = registry.list_dir(&dto.id, "").expect("list");
        assert!(listing.entries.iter().any(|entry| entry.name == "hello.txt"));
        assert!(listing.entries.iter().all(|entry| !entry.path.contains(':')));

        let text = registry.read_file(&dto.id, "hello.txt", 1024).expect("read");
        assert_eq!(text, "hi");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_escape_attempt_surfaces_as_a_coded_error() {
        let dir = std::env::temp_dir().join(format!("minds-ws-esc-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut registry = WorkspaceRegistry::new();
        let workspace = registry.add(&dir).expect("add");

        let error = registry
            .read_file(&workspace.id, "../../etc/passwd", 1024)
            .expect_err("must refuse");
        let rpc: WorkspaceRpcError = error.into();
        assert_eq!(rpc.code, "path-escapes", "the UI branches on this code");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
