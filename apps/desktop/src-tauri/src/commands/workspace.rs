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

/// An absolute path resolved to a workspace and a path relative to it.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocatedPathDto {
    pub workspace_id: String,
    pub path: String,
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
    registry
        .list()
        .into_iter()
        .map(WorkspaceDto::from)
        .collect()
}

/// Where an absolute path lives, as a workspace id plus a relative path.
///
/// The only command that takes an absolute path, and it never returns one: the
/// runtime reports tool arguments and session directories as absolute paths, and
/// the renderer needs to know which open folder they belong to. `null` means the
/// path is outside every workspace.
#[tauri::command]
pub fn locate_path(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    path: String,
) -> Option<LocatedPathDto> {
    let registry = registry.lock().expect("workspace registry lock");
    let (workspace_id, path) = registry.locate(std::path::Path::new(&path))?;
    Some(LocatedPathDto { workspace_id, path })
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

/// Replace a file's text, snapshotting the previous contents first.
///
/// The snapshot is taken here rather than in the editor so it covers every
/// writer: a save from the UI, and any future caller of the same command.
#[tauri::command]
pub fn write_workspace_file(
    app: tauri::AppHandle,
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
    text: String,
) -> Result<(), WorkspaceRpcError> {
    let previous = {
        let registry = registry.lock().expect("workspace registry lock");
        const MAX_SNAPSHOT_BYTES: u64 = 2 * 1024 * 1024;
        // A read failure means the file vanished; the write below will report it.
        registry
            .read_file(&workspace_id, &path, MAX_SNAPSHOT_BYTES)
            .ok()
    };
    if let (Some(previous), Ok(directory)) = (previous, app.path().app_data_dir()) {
        // The registry's `ws-N` id is reassigned on every restart; the canonical
        // root is the stable key that keeps a project's history to itself.
        let registry = registry.lock().expect("workspace registry lock");
        if let Ok(root) = registry.root(&workspace_id) {
            let store =
                minds_workspace::checkpoints::CheckpointStore::new(&directory.join("checkpoints"));
            // A failed snapshot must not stop the save the user asked for.
            let _ = store.record(&root.to_string_lossy(), &path, previous.as_bytes());
        }
    }

    let registry = registry.lock().expect("workspace registry lock");
    Ok(registry.write_file(&workspace_id, &path, &text)?)
}

/// Checkpoints recorded for one workspace file, newest first.
#[tauri::command]
pub fn list_checkpoints(
    app: tauri::AppHandle,
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
) -> Vec<minds_workspace::checkpoints::Checkpoint> {
    let Ok(directory) = app.path().app_data_dir() else {
        return Vec::new();
    };
    let registry = registry.lock().expect("workspace registry lock");
    let Ok(root) = registry.root(&workspace_id) else {
        return Vec::new();
    };
    minds_workspace::checkpoints::CheckpointStore::new(&directory.join("checkpoints"))
        .for_path(&root.to_string_lossy(), &path)
}

/// Restore one checkpoint, snapshotting the current contents first.
///
/// Restoring is itself undoable: the state being replaced becomes a checkpoint,
/// so a mistaken restore is one click away from being undone.
#[tauri::command]
pub fn restore_checkpoint(
    app: tauri::AppHandle,
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
    checkpoint_id: u64,
) -> Result<(), WorkspaceRpcError> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| WorkspaceRpcError {
            code: "io".into(),
            message: error.to_string(),
        })?;
    let store = minds_workspace::checkpoints::CheckpointStore::new(&directory.join("checkpoints"));
    let key = {
        let registry = registry.lock().expect("workspace registry lock");
        registry
            .root(&workspace_id)
            .map(|root| root.to_string_lossy().into_owned())
    }
    .map_err(|_| WorkspaceRpcError {
        code: "unknown-workspace".into(),
        message: "no such workspace".into(),
    })?;
    // Ownership is part of the lookup: an id from another project, or a legacy
    // record with no owner, must not write its bytes into this workspace.
    let contents = store
        .contents_for(checkpoint_id, &key, &path)
        .ok_or_else(|| WorkspaceRpcError {
            code: "unknown-checkpoint".into(),
            message: "no such checkpoint for this workspace and file".into(),
        })?;
    let text = String::from_utf8(contents).map_err(|_| WorkspaceRpcError {
        code: "invalid-checkpoint".into(),
        message: "checkpoint is not valid UTF-8".into(),
    })?;

    // Snapshot what is being replaced, so the restore can be undone too.
    {
        let registry = registry.lock().expect("workspace registry lock");
        if let Ok(current) = registry.read_file(&workspace_id, &path, 2 * 1024 * 1024) {
            let _ = store.record(&key, &path, current.as_bytes());
        }
    }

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
        assert!(
            !dto.name.contains(':'),
            "name must not be a path: {}",
            dto.name
        );

        let listing = registry.list_dir(&dto.id, "").expect("list");
        assert!(
            listing
                .entries
                .iter()
                .any(|entry| entry.name == "hello.txt")
        );
        assert!(
            listing
                .entries
                .iter()
                .all(|entry| !entry.path.contains(':'))
        );

        let text = registry
            .read_file(&dto.id, "hello.txt", 1024)
            .expect("read");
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
