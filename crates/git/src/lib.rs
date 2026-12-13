//! Read-only Git inspection for the workbench.
//!
//! Every answer comes from `git`'s own machine-readable output, never from
//! parsing human text: `status --porcelain=v2 -z` and `worktree list --porcelain
//! -z` are stable formats with a documented grammar. Nothing here runs a
//! mutating command — staging, committing and branching are separate actions
//! with their own review story, and a workbench that quietly changes a user's
//! repository is worse than one that cannot.
//!
//! Paths are returned workspace-relative, like the file tree, so the renderer
//! still never holds an absolute one.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// Path relative to the repository root, with `/` separators.
    pub path: String,
    /// Index and worktree status letters, as porcelain v2 reports them.
    pub index: char,
    pub worktree: char,
    pub staged: bool,
    pub untracked: bool,
    /// True when the path lies outside the opened workspace but inside the
    /// same repository. Such a file is still part of the index, so a commit
    /// from this panel includes it — hiding it would make the count a lie.
    #[serde(default)]
    pub outside_workspace: bool,
    /// Present only for a rename or copy.
    pub original_path: Option<String>,
}

/// The repository state behind a workspace directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryState {
    /// Branch name, or `None` when HEAD is detached.
    pub branch: Option<String>,
    pub detached: bool,
    /// True before the first commit.
    pub unborn: bool,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub stash_count: u32,
    pub changes: Vec<FileChange>,
}

/// One linked worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    /// Directory name for display; the full path stays in this crate.
    pub name: String,
    /// Branch the worktree has checked out, when it has one.
    pub branch: Option<String>,
    pub head: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub locked: bool,
    /// Primary worktree (`git worktree list` marks exactly one).
    pub main: bool,
}

/// Why a Git question could not be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    /// No `git` executable on this machine.
    NotInstalled,
    /// The directory is not inside a repository.
    NotARepository,
    /// `git` ran but reported a failure.
    Command(String),
    Io(String),
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotInstalled => write!(f, "git is not installed"),
            Self::NotARepository => write!(f, "not a git repository"),
            Self::Command(message) => write!(f, "git failed: {message}"),
            Self::Io(message) => write!(f, "{message}"),
        }
    }
}

/// Run `git -C <dir> <args>` and return stdout.
///
/// `-C` rather than setting the child's working directory: it keeps the call
/// correct even when the path is a verbatim Windows path, and it makes the
/// intent explicit at every call site.
fn run(directory: &Path, args: &[&str]) -> Result<String, GitError> {
    let mut command = Command::new("git");
    minds_runtime::console::hide_window(&mut command);
    command
        .arg("-C")
        .arg(strip_verbatim(directory))
        .args(args)
        // A repository can print a prompt for credentials; never hang on one.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let output =
        minds_runtime::console::output_bounded(&mut command, std::time::Duration::from_secs(30))
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => GitError::NotInstalled,
                _ => GitError::Io(error.to_string()),
            })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        // The one failure worth naming: a plain directory that is not a repo.
        if stderr.contains("not a git repository") {
            return Err(GitError::NotARepository);
        }
        return Err(GitError::Command(stderr));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A path `git` and the filesystem will accept as-is.
///
/// Workspace roots come from `canonicalize`, which on Windows returns a verbatim
/// path (`\\?\D:\work`). Git and `std::fs` both mishandle it when a relative
/// path is appended, so the prefix is removed at the boundary.
fn strip_verbatim(path: &Path) -> std::path::PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => std::path::PathBuf::from(rest),
        None => path.to_path_buf(),
    }
}

/// Whether `directory` is inside a work tree.
pub fn is_repository(directory: &Path) -> bool {
    matches!(
        run(directory, &["rev-parse", "--is-inside-work-tree"]),
        Ok(text) if text.trim() == "true"
    )
}

/// Read the repository state behind `directory`.
///
/// Status paths are relative to the *repository* root, so when the workspace is
/// a subdirectory they are rebased onto it: the renderer addresses files by
/// workspace-relative path, and a pathspec in repository space silently matches
/// nothing.
pub fn status(directory: &Path) -> Result<RepositoryState, GitError> {
    let raw = run(
        directory,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--show-stash",
            "--untracked-files=all",
            "-z",
        ],
    )?;
    let mut state = parse_status(&raw);
    let prefix = workspace_prefix(directory);
    if !prefix.is_empty() {
        state.changes = state
            .changes
            .into_iter()
            .map(|change| rebase(change, &prefix))
            .collect();
    }
    Ok(state)
}

/// Path from the repository root to `directory`, with a trailing slash.
///
/// Empty when the workspace *is* the repository root.
fn workspace_prefix(directory: &Path) -> String {
    run(directory, &["rev-parse", "--show-prefix"])
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

/// Express a repository-relative change as workspace-relative when it is under
/// `prefix`; otherwise mark it and keep the repository-relative path.
///
/// `status --porcelain=v2 -z` reports paths relative to the **repository root**
/// even when invoked through `-C <workspace>` (verified against git 2.53 on
/// Windows: with `-z` the change under `<repo>/module` prints as
/// `module/part.txt`, while `diff`/`add` pathspecs resolve against the cwd, so
/// the same file is addressed as `part.txt`). Status paths are therefore
/// rebased onto the workspace; pathspecs are passed through untouched.
///
/// Dropping out-of-workspace changes made the panel's staged count smaller than
/// the commit's actual scope: `git commit` uses the whole repository index, so
/// a file another client staged outside the opened folder would still be
/// committed while invisible here. Keeping it marked lets the panel show the
/// full list the commit will use.
fn rebase(change: FileChange, prefix: &str) -> FileChange {
    let inside = change.path.strip_prefix(prefix);
    match inside {
        Some(path) => {
            let original_path = change.original_path.as_ref().and_then(|original| {
                original
                    .strip_prefix(prefix)
                    .map(|relative| relative.to_string())
                    .or_else(|| Some(original.clone()))
            });
            FileChange {
                path: path.to_string(),
                original_path,
                ..change
            }
        }
        None => FileChange {
            outside_workspace: true,
            ..change
        },
    }
}

mod porcelain;
pub use porcelain::{parse_status, parse_worktrees, worktrees};

/// A file's diff against HEAD, or against the index when nothing is staged.
///
/// `--no-color` and a fixed unified context keep the output stable enough to
/// render; `--` ends option parsing so a path beginning with `-` is still a
/// path.
pub fn diff(directory: &Path, path: &str) -> Result<String, GitError> {
    // `git -C <workspace>` resolves pathspecs relative to the workspace — the
    // same space the caller's paths live in, so none of them is rewritten.
    let pathspec = path.to_string();
    // A staged-only change has no worktree diff, so try the index first: that
    // is the version the user will commit.
    let staged = run(
        directory,
        &["diff", "--cached", "--no-color", "--", &pathspec],
    )?;
    if !staged.trim().is_empty() {
        return Ok(staged);
    }
    let worktree = run(directory, &["diff", "--no-color", "--", &pathspec])?;
    if !worktree.trim().is_empty() {
        return Ok(worktree);
    }
    // Both diffs empty. Either the file is genuinely clean (staged and
    // committed by another client since), or it is untracked — `git diff`
    // reports nothing at all for an untracked path, and reading that as "no
    // change" is wrong, so the whole file is presented as pure additions.
    // The check is a single `ls-files`: only a file git does not track takes
    // the untracked view, so a clean tracked file keeps its empty diff instead
    // of being invented into a fully-added file.
    let tracked = run(directory, &["ls-files", "--error-unmatch", "--", &pathspec]);
    if tracked.is_ok() {
        return Ok(String::new());
    }
    untracked_diff(directory, path)
}

/// Present an untracked file as one hunk of added lines.
///
/// `git diff --no-index /dev/null <path>` would do this, but it exits non-zero
/// by design and its output names the absolute path. Building the hunk here is
/// both portable and takes the size limit into account.
fn untracked_diff(directory: &Path, path: &str) -> Result<String, GitError> {
    /// A file larger than this is not worth rendering line by line.
    const MAX_BYTES: u64 = 512 * 1024;

    let full = strip_verbatim(directory).join(path);
    let metadata = std::fs::metadata(&full).map_err(|error| GitError::Io(error.to_string()))?;
    if !metadata.is_file() {
        return Ok(String::new());
    }
    if metadata.len() > MAX_BYTES {
        return Ok(format!(
            "未跟踪文件，{0} 字节，超过 {MAX_BYTES} 字节的显示上限。\n",
            metadata.len()
        ));
    }
    let bytes = match std::fs::read(&full) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(String::new()),
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok("未跟踪文件，非 UTF-8（二进制），无法按行显示。\n".to_string());
    };
    if text.is_empty() {
        return Ok("未跟踪的空文件。\n".to_string());
    }

    let lines = text.lines().count();
    let mut out = String::new();
    out.push_str(&format!("diff --git a/{path} b/{path}\n"));
    out.push_str("new file\n");
    out.push_str(&format!("--- /dev/null\n+++ b/{path}\n"));
    out.push_str(&format!("@@ -0,0 +1,{lines} @@\n"));
    for line in text.lines() {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

/// Stage the given workspace-relative paths for the next commit.
///
/// The pathspec space is the workspace itself (`git -C <workspace>` resolves
/// pathspecs against its cwd), so the caller's paths go through untouched.
/// An empty list is a no-op rather than an error — `git add --` with no
/// pathspec would fail, but the caller's intent ("stage nothing") succeeded.
pub fn stage(directory: &Path, paths: &[String]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args: Vec<&str> = vec!["add", "--"];
    args.extend(paths.iter().map(String::as_str));
    run(directory, &args).map(|_| ())
}

/// Unstage the given paths: the index goes back to HEAD's version while the
/// worktree keeps its edits. Untracked files are untouched by `git reset`.
pub fn unstage(directory: &Path, paths: &[String]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args: Vec<&str> = vec!["reset", "--"];
    args.extend(paths.iter().map(String::as_str));
    run(directory, &args).map(|_| ())
}

/// Throw away unstaged edits to tracked files: the worktree goes back to the
/// index. Untracked files are refused rather than deleted — removing a file the
/// repository never knew about is not recoverable from git, so it is left to
/// the user. The caller is expected to snapshot contents first.
pub fn discard(directory: &Path, paths: &[String]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut check: Vec<&str> = vec!["ls-files", "--error-unmatch", "--"];
    check.extend(paths.iter().map(String::as_str));
    run(directory, &check).map_err(|_| GitError::Command("只能放弃已跟踪文件的改动".into()))?;
    let mut args: Vec<&str> = vec!["checkout", "--"];
    args.extend(paths.iter().map(String::as_str));
    run(directory, &args).map(|_| ())
}

/// Local branch names, current first is not guaranteed; sorted by git.
pub fn branches(directory: &Path) -> Result<Vec<String>, GitError> {
    let raw = run(directory, &["branch", "--format=%(refname:short)"])?;
    Ok(raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Switch to an existing local branch. Refused while the worktree has changes:
/// `git switch` would either carry them over silently or fail half-way, and
/// neither should happen behind a button.
pub fn switch_branch(directory: &Path, branch: &str) -> Result<(), GitError> {
    if branch.starts_with('-') || !branches(directory)?.iter().any(|name| name == branch) {
        return Err(GitError::Command("没有这个本地分支".into()));
    }
    if !status(directory)?.changes.is_empty() {
        return Err(GitError::Command(
            "有未提交的改动，先提交或放弃再切换分支".into(),
        ));
    }
    run(directory, &["switch", branch]).map(|_| ())
}

/// Commit the staged changes with the given message.
///
/// Returns `"<short-hash> <subject>"` of the new commit — the one line the UI
/// can show as confirmation without a second round-trip. An empty message is
/// rejected here: `git commit` would open an editor or fail depending on the
/// environment, and neither is acceptable for a headless call.
pub fn commit(directory: &Path, message: &str) -> Result<String, GitError> {
    if message.trim().is_empty() {
        return Err(GitError::Command("提交信息为空".into()));
    }
    run(directory, &["commit", "-m", message])?;
    let line = run(directory, &["log", "-1", "--pretty=%h %s"])?;
    Ok(line.trim().to_string())
}

#[cfg(test)]
mod tests;
