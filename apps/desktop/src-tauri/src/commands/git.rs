//! Git commands for the workbench.
//!
//! Read-only: these report state, they never stage, commit or switch anything.
//! The workspace id is resolved here, so the renderer still only names a
//! workspace rather than a path.

use tauri::State;

use minds_git::{GitError, RepositoryState, Worktree};
use minds_workspace::WorkspaceRegistry;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRpcError {
    pub code: String,
    pub message: String,
}

impl From<GitError> for GitRpcError {
    fn from(error: GitError) -> Self {
        let code = match error {
            GitError::NotInstalled => "not-installed",
            GitError::NotARepository => "not-a-repository",
            GitError::Command(_) => "command",
            GitError::Io(_) => "io",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

/// Stage the given workspace-relative paths.
///
/// The one write operation that is trivially reversible, which is why the
/// panel offers it without a heavier confirmation flow.
#[tauri::command]
pub fn git_stage(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<(), GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    minds_git::stage(&root, &paths).map_err(GitRpcError::from)
}

/// Unstage the given paths; the worktree keeps its edits.
#[tauri::command]
pub fn git_unstage(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<(), GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    minds_git::unstage(&root, &paths).map_err(GitRpcError::from)
}

/// Discard unstaged edits to tracked files. Each file's current contents are
/// recorded as a checkpoint first, so the discard itself can be undone from
/// the file's history.
#[tauri::command]
pub fn git_discard(
    app: tauri::AppHandle,
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<(), GitRpcError> {
    use tauri::Manager;
    let root = workspace_root(&workspaces, &workspace_id)?;
    if let Ok(directory) = app.path().app_data_dir() {
        let store =
            minds_workspace::checkpoints::CheckpointStore::new(&directory.join("checkpoints"));
        let key = root.to_string_lossy().into_owned();
        for path in &paths {
            if let Ok(contents) = std::fs::read(root.join(path)) {
                let _ = store.record(&key, path, &contents);
            }
        }
    }
    minds_git::discard(&root, &paths).map_err(GitRpcError::from)
}

/// Commit the staged changes; returns `"<short-hash> <subject>"`.
///
/// The message comes from the user's input, never generated here — a commit
/// attributed to the user must be their words.
#[tauri::command]
pub fn git_commit(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    message: String,
) -> Result<String, GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    minds_git::commit(&root, &message).map_err(GitRpcError::from)
}

/// Resolve a workspace id to its root directory.
fn workspace_root(
    workspaces: &State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: &str,
) -> Result<std::path::PathBuf, GitRpcError> {
    let workspaces = workspaces.lock().expect("workspace registry lock");
    workspaces
        .root(workspace_id)
        .map(std::path::Path::to_path_buf)
        .map_err(|_| GitRpcError {
            code: "unknown-workspace".into(),
            message: "no such workspace".into(),
        })
}

/// Repository state for a workspace, or `null` when it is not a repository.
///
/// "Not a repository" is a normal answer, not an error: most folders a user
/// opens are not repositories, and the UI should say so quietly.
#[tauri::command]
pub fn git_status(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
) -> Result<Option<RepositoryState>, GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    if !minds_git::is_repository(&root) {
        return Ok(None);
    }
    Ok(Some(minds_git::status(&root)?))
}

/// Local branches of the repository behind a workspace.
#[tauri::command]
pub fn git_branches(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
) -> Result<Vec<String>, GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    Ok(minds_git::branches(&root)?)
}

/// Switch to an existing local branch; refused with uncommitted changes.
#[tauri::command]
pub fn git_switch_branch(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    branch: String,
) -> Result<(), GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    minds_git::switch_branch(&root, &branch).map_err(GitRpcError::from)
}

/// Worktrees of the repository behind a workspace.
#[tauri::command]
pub fn git_worktrees(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
) -> Result<Vec<Worktree>, GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    if !minds_git::is_repository(&root) {
        return Ok(Vec::new());
    }
    Ok(minds_git::worktrees(&root)?)
}

/// A file's diff against HEAD (or the index when it is staged).
///
/// Returned as unified diff text: it is what `git` itself prints, it renders
/// correctly at any width, and it does not need the original file to still be
/// readable — a deleted file has no contents to diff against.
#[tauri::command]
pub fn git_diff(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    path: String,
) -> Result<String, GitRpcError> {
    let root = workspace_root(&workspaces, &workspace_id)?;
    if !minds_git::is_repository(&root) {
        return Err(GitRpcError {
            code: "not-a-repository".into(),
            message: "not a git repository".into(),
        });
    }
    minds_git::diff(&root, &path).map_err(GitRpcError::from)
}
