//! A bounded snapshot of Git-visible workspace content. A path and its XY
//! flags alone cannot detect a second edit to an already dirty file.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hasher};
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use minds_git::FileChange;

#[derive(Debug, PartialEq, Eq)]
pub struct WorkspaceVersion {
    root: PathBuf,
    head: Option<String>,
    files: BTreeMap<PathBuf, FileVersion>,
}

#[derive(Debug, PartialEq, Eq)]
struct FileVersion {
    index: char,
    worktree: char,
    // None denotes an observed deletion, never an unreadable file.
    content: Option<u64>,
}

pub fn relative_file(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && !path.to_string_lossy().contains('\u{fffd}')
}

impl WorkspaceVersion {
    /// One status read. Incomplete, over-budget, or non-Git snapshots cannot
    /// prove anything. Never follow an untracked link out of the workspace.
    pub fn capture(root: &Path) -> Option<Self> {
        let root = root.canonicalize().ok()?;
        let state = minds_git::status(&root).ok()?;
        if state.head.is_none() && !state.unborn {
            return None;
        }
        let mut changes = state.changes;
        changes.retain(|change| !change.outside_workspace);
        if changes.len() > 4096 {
            return None;
        }
        let versions = inspect_files(&root, &changes)?;
        let mut files = BTreeMap::new();
        for (change, version) in changes.into_iter().zip(versions) {
            files.insert(PathBuf::from(change.path), version);
            if change.index == 'R' || change.worktree == 'R' {
                let old = PathBuf::from(change.original_path?);
                if !relative_file(&old) {
                    return None;
                }
                files.entry(old).or_insert(FileVersion {
                    index: 'R',
                    worktree: '.',
                    content: None,
                });
            }
        }
        Some(Self {
            root,
            head: state.head,
            files,
        })
    }

    /// Only compare snapshots with the same base. Stage/unstage alone can
    /// invalidate a check, but cannot establish a change to file contents.
    pub fn delta(&self, end: &Self) -> Option<Vec<PathBuf>> {
        if self.root != end.root || self.head != end.head {
            return None;
        }
        let paths: BTreeSet<_> = self.files.keys().chain(end.files.keys()).collect();
        Some(
            paths
                .into_iter()
                .filter(|p| {
                    self.files.get(*p).map(|v| v.content) != end.files.get(*p).map(|v| v.content)
                })
                .cloned()
                .collect(),
        )
    }
}

/// Bounded parallel reads matter on large dirty Windows trees. All workers
/// share one byte budget and finish before this snapshot is made visible.
fn inspect_files(root: &Path, changes: &[FileChange]) -> Option<Vec<FileVersion>> {
    let bytes = AtomicU64::new(0);
    let inspect = |chunk: &[FileChange]| -> Option<Vec<FileVersion>> {
        chunk
            .iter()
            .map(|change| {
                if change.index == 'U' || change.worktree == 'U' {
                    return None;
                }
                let deleted = change.index == 'D' || change.worktree == 'D';
                let content = fingerprint(root, Path::new(&change.path), deleted, &bytes)?;
                Some(FileVersion {
                    index: change.index,
                    worktree: change.worktree,
                    content,
                })
            })
            .collect()
    };
    if changes.len() < 128 {
        return inspect(changes);
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for chunk in changes.chunks(changes.len().div_ceil(4)) {
            workers.push(
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || inspect(chunk))
                    .ok()?,
            );
        }
        let mut all = Vec::with_capacity(changes.len());
        for worker in workers {
            all.extend(worker.join().ok()??);
        }
        Some(all)
    })
}

fn fingerprint(root: &Path, file: &Path, deleted: bool, bytes: &AtomicU64) -> Option<Option<u64>> {
    if !relative_file(file) {
        return None;
    }
    let path = root.join(file);
    let metadata = match path.symlink_metadata() {
        Err(error) if deleted && error.kind() == ErrorKind::NotFound => return Some(None),
        result => result.ok()?,
    };
    if !metadata.is_file() || !path.canonicalize().ok()?.starts_with(root) {
        return None;
    }
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let remaining = MAX_BYTES.checked_sub(metadata.len())?;
    if bytes.fetch_add(metadata.len(), Ordering::Relaxed) > remaining {
        return None;
    }
    let mut reader = std::fs::File::open(path).ok()?.take(metadata.len() + 1);
    let mut hash = DefaultHasher::new();
    let mut buffer = [0; 16 * 1024];
    let mut total = 0;
    loop {
        let n = reader.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.write(&buffer[..n]);
    }
    (total == metadata.len()).then_some(Some(hash.finish()))
}
