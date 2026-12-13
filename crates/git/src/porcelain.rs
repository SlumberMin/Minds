//! Structured status and worktree records.
use super::*;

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
