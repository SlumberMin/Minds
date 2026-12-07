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
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(args)
        // A repository can print a prompt for credentials; never hang on one.
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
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

/// Whether `directory` is inside a work tree.
pub fn is_repository(directory: &Path) -> bool {
    matches!(
        run(directory, &["rev-parse", "--is-inside-work-tree"]),
        Ok(text) if text.trim() == "true"
    )
}

/// Read the repository state behind `directory`.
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
    Ok(parse_status(&raw))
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
fn parse_change<'a>(
    record: &str,
    rest: &mut impl Iterator<Item = &'a str>,
) -> Option<FileChange> {
    // `1 <XY> ... <path>` modified, `2 <XY> ... <path>` renamed/copied,
    // `u <XY> ... <path>` unmerged, `? <path>` untracked, `! <path>` ignored.
    let (kind, body) = record.split_once(' ')?;
    match kind {
        "1" | "2" => {
            let mut fields = body.splitn(9, ' ');
            let xy = fields.next()?;
            // `sub mH mI mW hH hI` sit between the XY code and the path.
            for _ in 0..6 {
                fields.next()?;
            }
            let path = fields.next()?.to_string();
            let (index, worktree) = xy_letters(xy)?;
            let original_path = if kind == "2" {
                rest.next().map(str::to_string)
            } else {
                None
            };
            Some(FileChange {
                path: normalise(&path),
                index,
                worktree,
                staged: index != '.',
                untracked: false,
                original_path: original_path.map(|path| normalise(&path)),
            })
        }
        "u" => {
            let mut fields = body.splitn(10, ' ');
            let xy = fields.next()?;
            for _ in 0..7 {
                fields.next()?;
            }
            let path = fields.next()?.to_string();
            let (index, worktree) = xy_letters(xy)?;
            Some(FileChange {
                path: normalise(&path),
                index,
                worktree,
                staged: index != '.',
                untracked: false,
                original_path: None,
            })
        }
        "?" => Some(FileChange {
            path: normalise(body),
            index: '?',
            worktree: '?',
            staged: false,
            untracked: true,
            original_path: None,
        }),
        _ => None,
    }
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
        let raw = "2 R. N... 100644 100644 100644 abc def new/name.rs\0old/name.rs\0? other.txt\0";
        let state = parse_status(raw);
        assert_eq!(state.changes.len(), 2);
        assert_eq!(state.changes[0].path, "new/name.rs");
        assert_eq!(state.changes[0].original_path.as_deref(), Some("old/name.rs"));
        assert_eq!(state.changes[1].path, "other.txt");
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
