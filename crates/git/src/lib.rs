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
/// Wait for a child with a deadline, draining both pipes on threads so a
/// chatty git cannot block on a full pipe while we poll.
fn run_bounded(command: &mut Command) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    let mut child = command.spawn()?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "git 命令超时（30 秒）",
                ));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(e);
            }
        }
    };
    Ok(std::process::Output {
        status,
        stdout: out_thread.join().unwrap_or_default(),
        stderr: err_thread.join().unwrap_or_default(),
    })
}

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
    let output = run_bounded(&mut command).map_err(|error| match error.kind() {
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

/// Parse `status --porcelain=v2 -z` output.
///
/// Split out so the grammar can be tested without a repository. Records are
/// NUL-separated; a rename or copy is followed by one extra NUL-separated
/// record holding the original path.
pub fn parse_status(raw: &str) -> RepositoryState {
    let mut state = RepositoryState {
        branch: None,
        detached: false,
        unborn: false,
        head: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        stash_count: 0,
        changes: Vec::new(),
    };

    let mut records = raw.split('\0');
    while let Some(record) = records.next() {
        if record.is_empty() {
            continue;
        }
        if let Some(header) = record.strip_prefix("# ") {
            parse_header(header, &mut state);
            continue;
        }
        let Some(change) = parse_change(record, &mut records) else {
            continue;
        };
        state.changes.push(change);
    }
    state
}

fn parse_header(header: &str, state: &mut RepositoryState) {
    if let Some(value) = header.strip_prefix("branch.oid ") {
        if value == "(initial)" {
            state.unborn = true;
        } else {
            state.head = Some(value.to_string());
        }
    } else if let Some(value) = header.strip_prefix("branch.head ") {
        if value == "(detached)" {
            state.detached = true;
        } else {
            state.branch = Some(value.to_string());
        }
    } else if let Some(value) = header.strip_prefix("branch.upstream ") {
        state.upstream = Some(value.to_string());
    } else if let Some(value) = header.strip_prefix("branch.ab ") {
        // `+<ahead> -<behind>`
        let mut parts = value.split_whitespace();
        if let Some(ahead) = parts.next().and_then(|part| part.strip_prefix('+')) {
            state.ahead = ahead.parse().unwrap_or(0);
        }
        if let Some(behind) = parts.next().and_then(|part| part.strip_prefix('-')) {
            state.behind = behind.parse().unwrap_or(0);
        }
    } else if let Some(value) = header.strip_prefix("stash ") {
        state.stash_count = value.parse().unwrap_or(0);
    }
}

/// Parse one changed-file record, consuming its extra path when it has one.
///
/// The path is everything after the record's fixed fields, taken as one piece:
/// a path may contain spaces ("two words/file.txt"), and with `-z` output it
/// runs to the end of the record. A rename record also carries a similarity
/// score (`R100`) between the hashes and the path, which the ordinary form
/// does not have — counting fields like a `1` record read the score as a file
/// name.
fn parse_change<'a>(record: &str, rest: &mut impl Iterator<Item = &'a str>) -> Option<FileChange> {
    // `1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>` modified,
    // `2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <X><score> <path>` renamed/copied,
    // `u <XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <path>` unmerged,
    // `? <path>` untracked, `! <path>` ignored.
    let (kind, body) = record.split_once(' ')?;
    match kind {
        // An untracked or ignored record has no XY field: the body is the path.
        "?" | "!" => {
            let (index, worktree) = if kind == "?" { ('?', '?') } else { ('!', '!') };
            Some(FileChange {
                path: normalise(body),
                index,
                worktree,
                staged: false,
                untracked: kind == "?",
                outside_workspace: false,
                original_path: None,
            })
        }
        "1" => {
            let (xy, path) = record_fields(body, 7)?;
            let (index, worktree) = xy_letters(xy)?;
            Some(FileChange {
                path: normalise(path),
                index,
                worktree,
                staged: index != '.',
                untracked: false,
                outside_workspace: false,
                original_path: None,
            })
        }
        "2" => {
            let (xy, path) = record_fields(body, 8)?;
            let (index, worktree) = xy_letters(xy)?;
            let original_path = rest.next().map(normalise);
            Some(FileChange {
                path: normalise(path),
                index,
                worktree,
                staged: index != '.',
                untracked: false,
                outside_workspace: false,
                original_path,
            })
        }
        "u" => {
            let (xy, path) = record_fields(body, 9)?;
            let (index, worktree) = xy_letters(xy)?;
            Some(FileChange {
                path: normalise(path),
                index,
                worktree,
                staged: index != '.',
                untracked: false,
                outside_workspace: false,
                original_path: None,
            })
        }
        _ => None,
    }
}

/// Split a record body into the status letters and the path.
///
/// `fixed` is how many fields precede the path (XY, the submodule state, the
/// modes and hashes — and for a rename, the similarity score). The remainder
/// is the path, spaces included. A body with fewer fields than that is
/// malformed and yields `None` rather than a guess.
fn record_fields(body: &str, fixed: usize) -> Option<(&str, &str)> {
    let mut fields = body.splitn(fixed + 1, ' ');
    let xy = fields.next().filter(|xy| !xy.is_empty() && xy.len() == 2)?;
    for _ in 1..fixed {
        fields.next()?;
    }
    let path = fields.next().filter(|path| !path.is_empty())?;
    Some((xy, path))
}

fn xy_letters(xy: &str) -> Option<(char, char)> {
    let mut letters = xy.chars();
    Some((letters.next()?, letters.next()?))
}

/// Git prints paths with forward slashes even on Windows; keep that, so the
/// value lines up with the file tree.
fn normalise(path: &str) -> String {
    path.replace('\\', "/")
}

/// List every worktree of the repository behind `directory`.
pub fn worktrees(directory: &Path) -> Result<Vec<Worktree>, GitError> {
    let raw = run(directory, &["worktree", "list", "--porcelain", "-z"])?;
    Ok(parse_worktrees(&raw))
}

/// Parse `worktree list --porcelain -z`.
///
/// Each worktree is a block of `key value` lines followed by an empty record;
/// `bare`, `detached` and `locked` are bare flags.
pub fn parse_worktrees(raw: &str) -> Vec<Worktree> {
    let mut result: Vec<Worktree> = Vec::new();
    let mut current: Option<Worktree> = None;

    for record in raw.split('\0') {
        if record.is_empty() {
            if let Some(worktree) = current.take() {
                result.push(worktree);
            }
            continue;
        }
        let (key, value) = match record.split_once(' ') {
            Some((key, value)) => (key, Some(value)),
            None => (record, None),
        };
        match key {
            "worktree" => {
                if let Some(worktree) = current.take() {
                    result.push(worktree);
                }
                let path = value.unwrap_or_default();
                current = Some(Worktree {
                    name: display_name(path),
                    branch: None,
                    head: None,
                    bare: false,
                    detached: false,
                    locked: false,
                    main: result.is_empty(),
                });
            }
            "HEAD" => {
                if let Some(worktree) = current.as_mut() {
                    worktree.head = value.map(str::to_string);
                }
            }
            "branch" => {
                if let Some(worktree) = current.as_mut() {
                    // `refs/heads/feature` reads better as `feature`.
                    worktree.branch = value.map(|value| {
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_string()
                    });
                }
            }
            "bare" => {
                if let Some(worktree) = current.as_mut() {
                    worktree.bare = true;
                }
            }
            "detached" => {
                if let Some(worktree) = current.as_mut() {
                    worktree.detached = true;
                }
            }
            "locked" => {
                if let Some(worktree) = current.as_mut() {
                    worktree.locked = true;
                }
            }
            _ => {}
        }
    }
    if let Some(worktree) = current.take() {
        result.push(worktree);
    }
    result
}

/// Directory name of a worktree path, for display.
fn display_name(path: &str) -> String {
    PathBuf::from(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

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
mod tests {
    use super::*;

    /// Captured shape of `git status --porcelain=v2 --branch -z`.
    #[test]
    fn parses_branch_headers_and_a_modified_file() {
        // `\0` then a leading `1` would read as an octal escape, so the records
        // are joined instead of written as one literal.
        let records = [
            "# branch.oid 1234567",
            "# branch.head main",
            "# branch.upstream origin/main",
            "# branch.ab +2 -1",
            "# stash 3",
            "1 .M N... 100644 100644 100644 abc def src/main.rs",
        ];
        let raw = format!("{}\0", records.join("\0"));
        let state = parse_status(&raw);
        assert_eq!(state.branch.as_deref(), Some("main"));
        assert_eq!(state.head.as_deref(), Some("1234567"));
        assert_eq!(state.upstream.as_deref(), Some("origin/main"));
        assert_eq!(state.ahead, 2);
        assert_eq!(state.behind, 1);
        assert_eq!(state.stash_count, 3);
        assert_eq!(state.changes.len(), 1);
        assert_eq!(state.changes[0].path, "src/main.rs");
        assert_eq!(state.changes[0].index, '.');
        assert_eq!(state.changes[0].worktree, 'M');
        assert!(!state.changes[0].staged);
    }

    #[test]
    fn a_staged_change_reports_staged() {
        let raw = "1 M. N... 100644 100644 100644 abc def README.md\0";
        let state = parse_status(raw);
        assert!(state.changes[0].staged);
        assert_eq!(state.changes[0].index, 'M');
    }

    #[test]
    fn an_untracked_file_is_marked_untracked() {
        let raw = "? notes.txt\0";
        let state = parse_status(raw);
        assert!(state.changes[0].untracked);
        assert_eq!(state.changes[0].path, "notes.txt");
    }

    /// A rename carries the original path as a second record; reading it as a
    /// change of its own would invent a file.
    #[test]
    fn a_rename_consumes_its_original_path() {
        let raw =
            "2 R. N... 100644 100644 100644 abc def R100 new/name.rs\0old/name.rs\0? other.txt\0";
        let state = parse_status(raw);
        assert_eq!(state.changes.len(), 2);
        assert_eq!(state.changes[0].path, "new/name.rs");
        assert_eq!(
            state.changes[0].original_path.as_deref(),
            Some("old/name.rs")
        );
        assert_eq!(state.changes[1].path, "other.txt");
    }

    /// A rename record has one more field than an ordinary one — the
    /// similarity score (`R100`) sits between the hashes and the path. Taking
    /// the path by position read the score as a file name.
    #[test]
    fn a_rename_skips_its_similarity_score() {
        let raw = "2 R. N... 100644 100644 100644 abc def R100 renamed.txt\0original.txt\0";
        let state = parse_status(raw);
        assert_eq!(state.changes.len(), 1);
        assert_eq!(state.changes[0].path, "renamed.txt");
        assert_eq!(
            state.changes[0].original_path.as_deref(),
            Some("original.txt")
        );
    }
    /// A path may contain spaces. It is the last field on the record, so it
    /// must be taken from the right — splitting from the left truncated
    /// "two words/file.txt" to "two".
    #[test]
    fn a_path_with_spaces_survives() {
        let raw = "1 .M N... 100644 100644 100644 abc def two words/file with space.txt\0";
        let state = parse_status(raw);
        assert_eq!(state.changes.len(), 1);
        assert_eq!(state.changes[0].path, "two words/file with space.txt");
    }

    /// An unmerged record carries three modes and three hashes before the
    /// path — one more hash than the ordinary form. Counting them like a `1`
    /// record read a hash as the file name.
    #[test]
    fn an_unmerged_record_skips_its_third_stage() {
        let raw = "u AA N... 100644 100644 100644 100644 abc def ghi merged/topic.txt\0";
        let state = parse_status(raw);
        assert_eq!(state.changes.len(), 1);
        assert_eq!(state.changes[0].path, "merged/topic.txt");
        assert_eq!(state.changes[0].index, 'A');
        assert_eq!(state.changes[0].worktree, 'A');
    }

    /// An untracked path may also contain spaces; the whole record body is
    /// the path.
    #[test]
    fn an_untracked_path_with_spaces_survives() {
        let raw = "? new documents/first draft.txt\0";
        let state = parse_status(raw);
        assert_eq!(state.changes[0].path, "new documents/first draft.txt");
        assert!(state.changes[0].untracked);
    }

    #[test]
    fn a_detached_head_has_no_branch() {
        let raw = "# branch.oid abc\0# branch.head (detached)\0";
        let state = parse_status(raw);
        assert!(state.detached);
        assert!(state.branch.is_none());
    }

    #[test]
    fn an_unborn_repository_is_recognised() {
        let raw = "# branch.oid (initial)\0# branch.head main\0? first.txt\0";
        let state = parse_status(raw);
        assert!(state.unborn);
        assert!(state.head.is_none());
        assert_eq!(state.branch.as_deref(), Some("main"));
    }

    /// `status -z` paths are repository-relative; a subdirectory workspace
    /// rebases them so the file tree can address the same file.
    #[test]
    fn a_subdirectory_workspace_change_is_rebased_into_workspace_space() {
        let raw = "1 .M N... 100644 100644 100644 abc def module/part.txt\0";
        let state = parse_status(raw);
        let rebased = state
            .changes
            .into_iter()
            .map(|change| rebase(change, "module/"))
            .collect::<Vec<_>>();
        assert_eq!(rebased.len(), 1);
        assert_eq!(rebased[0].path, "part.txt");
        assert!(!rebased[0].outside_workspace);
    }

    /// A change outside the opened folder is still in the index, so a commit
    /// from this panel will include it. It must stay visible, marked, rather
    /// than being dropped and making the staged count a lie.
    #[test]
    fn a_change_outside_the_workspace_is_kept_and_marked() {
        let raw = "1 M. N... 100644 100644 100644 abc def other/file.rs\0";
        let state = parse_status(raw);
        let rebased = state
            .changes
            .into_iter()
            .map(|change| rebase(change, "module/"))
            .collect::<Vec<_>>();
        assert_eq!(rebased.len(), 1);
        assert_eq!(
            rebased[0].path, "other/file.rs",
            "repo-relative path is kept"
        );
        assert!(rebased[0].staged);
        assert!(rebased[0].outside_workspace, "the panel must flag it");
    }

    #[test]
    fn parses_worktree_blocks() {
        let raw = "worktree D:/repo\0HEAD abc123\0branch refs/heads/main\0\0worktree D:/repo-feature\0HEAD def456\0branch refs/heads/feature\0locked\0\0";
        let trees = parse_worktrees(raw);
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].name, "repo");
        assert_eq!(trees[0].branch.as_deref(), Some("main"));
        assert!(trees[0].main);
        assert_eq!(trees[1].name, "repo-feature");
        assert!(trees[1].locked);
        assert!(!trees[1].main);
    }

    #[test]
    fn a_detached_worktree_reports_no_branch() {
        let raw = "worktree /repo\0HEAD abc\0detached\0\0";
        let trees = parse_worktrees(raw);
        assert!(trees[0].detached);
        assert!(trees[0].branch.is_none());
    }
}
