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
