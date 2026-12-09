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
    let directory = app.path().app_data_dir().map_err(|error| GitRpcError {
        code: "snapshot-failed".into(),
        message: format!("无法定位快照目录，未放弃改动：{error}"),
    })?;
    let store = minds_workspace::checkpoints::CheckpointStore::new(&directory.join("checkpoints"));
    snapshot_before_discard(&store, &root, &paths)?;
    minds_git::discard(&root, &paths).map_err(GitRpcError::from)
}

/// Save every file in the request and read each snapshot back before git is
/// allowed to throw the edits away (audit 2026-12-09, blocker 3). Any file
/// that cannot be read, recorded or read back stops the whole discard, so the
/// worktree is untouched whenever the recovery material is not there.
fn snapshot_before_discard(
    store: &minds_workspace::checkpoints::CheckpointStore,
    root: &std::path::Path,
    paths: &[String],
) -> Result<(), GitRpcError> {
    let key = root.to_string_lossy().into_owned();
    let refuse = |path: &str, why: &str| GitRpcError {
        code: "snapshot-failed".into(),
        message: format!("「{path}」{why}，未放弃任何改动"),
    };
    for path in paths {
        let contents = std::fs::read(root.join(path)).map_err(|_| refuse(path, "读取失败"))?;
        let saved = store
            .record(&key, path, &contents)
            .ok_or_else(|| refuse(path, "快照保存失败"))?;
        if store.contents_for(saved.id, &key, path).as_deref() != Some(contents.as_slice()) {
            return Err(refuse(path, "快照无法读回"));
        }
    }
    Ok(())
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

#[cfg(test)]
mod discard_tests {
    use super::snapshot_before_discard;
    use minds_workspace::checkpoints::CheckpointStore;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("minds-discard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp");
        dir
    }

    #[test]
    fn a_missing_file_stops_the_discard() {
        let root = temp("missing");
        let store = CheckpointStore::new(&root.join("cp"));
        assert!(snapshot_before_discard(&store, &root, &["nope.txt".into()]).is_err());
    }

    #[test]
    fn an_unwritable_store_stops_the_discard_and_keeps_the_file() {
        let root = temp("unwritable");
        std::fs::write(root.join("a.txt"), "keep").expect("write");
        // A file where the store directory should be: nothing can be recorded.
        std::fs::write(root.join("cp"), "").expect("block");
        let store = CheckpointStore::new(&root.join("cp"));
        assert!(snapshot_before_discard(&store, &root, &["a.txt".into()]).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).expect("read"),
            "keep"
        );
    }

    #[test]
    fn same_named_files_in_two_workspaces_keep_their_own_snapshot() {
        let base = temp("two");
        let (one, two) = (base.join("one"), base.join("two"));
        std::fs::create_dir_all(&one).expect("one");
        std::fs::create_dir_all(&two).expect("two");
        std::fs::write(one.join("a.txt"), "one").expect("w");
        std::fs::write(two.join("a.txt"), "two").expect("w");
        let store = CheckpointStore::new(&base.join("cp"));
        snapshot_before_discard(&store, &one, &["a.txt".into()]).expect("one");
        snapshot_before_discard(&store, &two, &["a.txt".into()]).expect("two");
        let latest = |root: &std::path::Path| {
            let key = root.to_string_lossy().into_owned();
            let id = store.for_path(&key, "a.txt")[0].id;
            store.contents_for(id, &key, "a.txt").expect("contents")
        };
        assert_eq!(latest(&one), b"one");
        assert_eq!(latest(&two), b"two");
    }
}
