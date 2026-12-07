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
