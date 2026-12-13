//! Workspace registry.
//!
//! A workspace is a directory the user opened. The renderer never receives its
//! absolute path: it gets an opaque id and a display name, and every file
//! operation names the workspace plus a path *relative to it*. That is what
//! "no-path read model" means in the migration plan (3.1) — the boundary is the
//! only place an absolute path exists, so a compromised or buggy renderer cannot
//! ask for `C:\Users\...\.ssh`.
//!
//! Ported constraints from OMP Studio's `workspace-files.ts`: relative paths
//! only, no `..`, no absolute paths, entry-count cap, and ignored directories.

pub mod checkpoints;

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Maximum entries returned for one directory listing.
pub const MAX_ENTRIES: usize = 5_000;

/// Directories never walked. `.git` and `node_modules` are noise for a human
/// browsing a project, and both can contain tens of thousands of entries.
pub const IGNORED_DIRECTORIES: &[&str] = &[".git", "node_modules", "target", "dist", ".research"];

/// A workspace as the renderer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    /// Opaque handle. Stable for the lifetime of the registry entry.
    pub id: String,
    /// Directory name for display; never a full path.
    pub name: String,
}

/// Why a path or workspace request was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceError {
    UnknownWorkspace,
    /// The relative path tried to leave the workspace.
    EscapesWorkspace {
        path: String,
    },
    /// The path was absolute, empty, or otherwise not acceptable.
    InvalidPath {
        path: String,
        reason: String,
    },
    /// Fewer entries than requested were available because the cap was hit.
    TooManyEntries {
        shown: usize,
    },
    Io(String),
}

impl std::fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownWorkspace => write!(f, "unknown workspace"),
            Self::EscapesWorkspace { path } => write!(f, "{path} escapes the workspace"),
            Self::InvalidPath { path, reason } => write!(f, "invalid path {path}: {reason}"),
            Self::TooManyEntries { shown } => write!(f, "listing truncated at {shown} entries"),
            Self::Io(message) => write!(f, "{message}"),
        }
    }
}

/// Kind of entry in a listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
}

/// One row of a directory listing. `path` is relative to the workspace root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub kind: EntryKind,
    /// Bytes for files; `None` for directories and unreadable entries.
    pub size: Option<u64>,
}

/// A directory listing, directories first then files, each alphabetically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub workspace_id: String,
    /// Relative path of the listed directory; empty for the root.
    pub path: String,
    pub entries: Vec<DirEntry>,
    pub truncated: bool,
}

/// The registry. Holds absolute roots; hands out ids.
#[derive(Debug, Default)]
pub struct WorkspaceRegistry {
    roots: BTreeMap<String, PathBuf>,
    next_id: u64,
}

impl WorkspaceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a directory. Fails when it is not a directory, so the UI cannot
    /// create a workspace that will fail on first use.
    pub fn add(&mut self, root: &Path) -> Result<Workspace, WorkspaceError> {
        if !root.is_dir() {
            return Err(WorkspaceError::InvalidPath {
                path: root.display().to_string(),
                reason: "not a directory".into(),
            });
        }
        // Canonicalise so later containment checks compare real paths, not
        // whatever form the caller passed (`..`, symlinks, short names).
        let canonical = root
            .canonicalize()
            .map_err(|error| WorkspaceError::Io(error.to_string()))?;

        self.next_id += 1;
        let id = format!("ws-{}", self.next_id);
        let name = canonical
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| canonical.display().to_string());
        self.roots.insert(id.clone(), canonical);
        Ok(Workspace { id, name })
    }

    pub fn list(&self) -> Vec<Workspace> {
        self.roots
            .iter()
            .map(|(id, root)| Workspace {
                id: id.clone(),
                name: root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| root.display().to_string()),
            })
            .collect()
    }

    pub fn root(&self, id: &str) -> Result<&Path, WorkspaceError> {
        self.roots
            .get(id)
            .map(PathBuf::as_path)
            .ok_or(WorkspaceError::UnknownWorkspace)
    }

    /// Every root, for persistence. Absolute paths never leave the shell, so
    /// this is deliberately not part of any command surface.
    pub fn roots(&self) -> Vec<PathBuf> {
        self.roots.values().cloned().collect()
    }

    /// Which workspace an absolute path belongs to, and where inside it.
    ///
    /// This is the one place an absolute path comes back in: the runtime reports
    /// tool arguments and session working directories as absolute paths, and the
    /// renderer may only ask "which workspace is this in". `None` means the path
    /// is outside every open folder — the UI then says so instead of guessing a
    /// workspace, and no root is exposed for the caller to work around.
    pub fn locate(&self, path: &Path) -> Option<(String, String)> {
        let resolved = resolve_existing(path)?;
        for (id, root) in &self.roots {
            if let Ok(relative) = resolved.strip_prefix(root) {
                let relative = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                return Some((id.clone(), relative));
            }
        }
        None
    }

    /// Re-add directories saved by a previous run.
    ///
    /// Failures are skipped rather than propagated: a folder can be deleted,
    /// renamed, or live on an unmounted drive, and one missing entry must not
    /// stop the others from opening. Returns how many were restored.
    pub fn restore(&mut self, roots: &[PathBuf]) -> usize {
        roots.iter().filter(|root| self.add(root).is_ok()).count()
    }

    /// List one directory. `relative` is workspace-relative; empty means root.
    pub fn list_dir(&self, id: &str, relative: &str) -> Result<DirListing, WorkspaceError> {
        let root = self.root(id)?;
        let relative = normalise_relative(relative)?;
        let target = resolve_inside(root, &relative)?;

        let mut entries = Vec::new();
        let mut truncated = false;
        let read =
            std::fs::read_dir(&target).map_err(|error| WorkspaceError::Io(error.to_string()))?;
        for entry in read {
            if entries.len() >= MAX_ENTRIES {
                truncated = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                // One unreadable child must not hide the rest of the directory.
                Err(_) => continue,
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let metadata = entry.metadata().ok();
            let kind = match metadata.as_ref() {
                Some(metadata) if metadata.is_dir() => EntryKind::Directory,
                Some(metadata) if metadata.is_symlink() => EntryKind::Symlink,
                Some(_) => EntryKind::File,
                None => continue,
            };
            if kind == EntryKind::Directory && IGNORED_DIRECTORIES.contains(&name.as_str()) {
                continue;
            }
            entries.push(DirEntry {
                path: if relative.is_empty() {
                    name.clone()
                } else {
                    format!("{relative}/{name}")
                },
                name,
                kind,
                size: metadata
                    .as_ref()
                    .filter(|metadata| metadata.is_file())
                    .map(|metadata| metadata.len()),
            });
        }

        entries.sort_by(|left, right| {
            // Directories first, then by name, case-insensitively: that is how a
            // file tree is read.
            let left_rank = matches!(left.kind, EntryKind::Directory);
            let right_rank = matches!(right.kind, EntryKind::Directory);
            right_rank
                .cmp(&left_rank)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });

        Ok(DirListing {
            workspace_id: id.to_string(),
            path: relative,
            entries,
            truncated,
        })
    }

    /// Read a file as UTF-8 text. Binary files are refused with a clear reason
    /// rather than returned as mojibake.
    pub fn read_file(
        &self,
        id: &str,
        relative: &str,
        max_bytes: u64,
    ) -> Result<String, WorkspaceError> {
        let root = self.root(id)?;
        let relative = normalise_relative(relative)?;
        if relative.is_empty() {
            return Err(WorkspaceError::InvalidPath {
                path: relative,
                reason: "a directory is not a file".into(),
            });
        }
        let target = resolve_inside(root, &relative)?;
        let metadata =
            std::fs::metadata(&target).map_err(|error| WorkspaceError::Io(error.to_string()))?;
        if !metadata.is_file() {
            return Err(WorkspaceError::InvalidPath {
                path: relative,
                reason: "not a file".into(),
            });
        }
        if metadata.len() > max_bytes {
            return Err(WorkspaceError::InvalidPath {
                path: relative,
                reason: format!(
                    "{} bytes exceeds the {max_bytes}-byte limit",
                    metadata.len()
                ),
            });
        }
        let bytes =
            std::fs::read(&target).map_err(|error| WorkspaceError::Io(error.to_string()))?;
        String::from_utf8(bytes).map_err(|_| WorkspaceError::InvalidPath {
            path: relative,
            reason: "not valid UTF-8 (binary file)".into(),
        })
    }

    /// Replace a file's contents.
    ///
    /// Same containment rules as `read_file`: the target must already exist as a
    /// file inside the workspace, so a save cannot create files elsewhere or
    /// turn a directory into one. Writing through a temp file in the same
    /// directory keeps a crash from truncating the original.
    pub fn write_file(&self, id: &str, relative: &str, text: &str) -> Result<(), WorkspaceError> {
        let root = self.root(id)?;
        let relative = normalise_relative(relative)?;
        if relative.is_empty() {
            return Err(WorkspaceError::InvalidPath {
                path: relative,
                reason: "a directory is not a file".into(),
            });
        }
        // Resolving first runs the canonical containment check before anything
        // touches the filesystem.
        let target = resolve_inside(root, &relative)?;
        let metadata =
            std::fs::metadata(&target).map_err(|error| WorkspaceError::Io(error.to_string()))?;
        if !metadata.is_file() {
            return Err(WorkspaceError::InvalidPath {
                path: relative,
                reason: "not a file".into(),
            });
        }
        let temp = target.with_extension("minds-save");
        std::fs::write(&temp, text.as_bytes())
            .map_err(|error| WorkspaceError::Io(error.to_string()))?;
        std::fs::rename(&temp, &target).map_err(|error| {
            // A failed rename must not leave the scratch file behind.
            let _ = std::fs::remove_file(&temp);
            WorkspaceError::Io(error.to_string())
        })
    }
}

mod paths;
pub use paths::normalise_relative;
use paths::{resolve_existing, resolve_inside};

#[cfg(test)]
mod tests;
