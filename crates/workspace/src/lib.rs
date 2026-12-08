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

/// Validate a workspace-relative path.
///
/// Rejects absolute paths, drive letters and any `..` component. This is the
/// security boundary: everything above it deals in paths the user could have
/// clicked, never arbitrary input.
pub fn normalise_relative(value: &str) -> Result<String, WorkspaceError> {
    let trimmed = value.trim().trim_start_matches("./").replace('\\', "/");
    if trimmed.is_empty() || trimmed == "." {
        return Ok(String::new());
    }
    if trimmed.starts_with('/') || trimmed.contains(':') {
        return Err(WorkspaceError::InvalidPath {
            path: value.to_string(),
            reason: "workspace paths are relative".into(),
        });
    }
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(WorkspaceError::EscapesWorkspace {
                path: value.to_string(),
            });
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

/// Join a validated relative path onto the canonical root, then confirm the
/// result is still inside it. The second check catches symlinks that resolve
/// outside even though the relative path looked fine.
fn resolve_inside(root: &Path, relative: &str) -> Result<PathBuf, WorkspaceError> {
    let target = if relative.is_empty() {
        root.to_path_buf()
    } else {
        root.join(relative)
    };

    // Compare components rather than strings: a textual prefix check would treat
    // `/a/b-other` as inside `/a/b`.
    if !contains(root, &target) {
        return Err(WorkspaceError::EscapesWorkspace {
            path: relative.to_string(),
        });
    }

    // If the target exists, follow symlinks and re-check.
    if let Ok(canonical) = target.canonicalize()
        && !contains(root, &canonical)
    {
        return Err(WorkspaceError::EscapesWorkspace {
            path: relative.to_string(),
        });
    }
    Ok(target)
}

fn contains(root: &Path, candidate: &Path) -> bool {
    let mut root_components = root.components();
    for component in candidate.components() {
        match root_components.next() {
            Some(expected) if expected == component => continue,
            Some(_) => return false,
            // Candidate is longer than the root: fine, that is "inside".
            None => return !has_parent_step(candidate),
        }
    }
    // Candidate is the root itself or shorter.
    true
}

fn has_parent_step(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

/// Canonicalise a path that may not exist yet.
///
/// A tool can name a file it is about to create, so `canonicalize` alone would
/// refuse to place the most interesting paths. The deepest existing ancestor is
/// canonicalised instead and the missing tail re-attached, which keeps symlink
/// and `..` resolution in the part that exists.
fn resolve_existing(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cursor = path;
    while let Some(parent) = cursor.parent() {
        tail.push(cursor.file_name()?.to_os_string());
        if let Ok(canonical) = parent.canonicalize() {
            let mut resolved = canonical;
            for segment in tail.iter().rev() {
                resolved.push(segment);
            }
            return Some(resolved);
        }
        cursor = parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_workspace(name: &str) -> (PathBuf, WorkspaceRegistry, String) {
        let dir =
            std::env::temp_dir().join(format!("minds-workspace-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("README.md"), "# hello").unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
        fs::create_dir_all(dir.join("node_modules")).unwrap();
        fs::write(dir.join("node_modules/junk.js"), "x").unwrap();

        let mut registry = WorkspaceRegistry::new();
        let workspace = registry.add(&dir).unwrap();
        (dir, registry, workspace.id)
    }

    #[test]
    fn adding_a_directory_yields_an_opaque_id_and_a_name() {
        let (_dir, _registry, id) = temp_workspace("add");
        assert!(id.starts_with("ws-"));
    }

    /// A restart must bring the user's folders back: the alternative is making
    /// them pick the same directory again on every launch.
    #[test]
    fn roots_survive_a_round_trip_through_restore() {
        let (dir, registry, _id) = temp_workspace("restore");
        let saved = registry.roots();
        assert_eq!(saved.len(), 1);

        let mut fresh = WorkspaceRegistry::new();
        assert_eq!(fresh.restore(&saved), 1);
        assert_eq!(fresh.list().len(), 1);
        assert_eq!(
            fresh.root(&fresh.list()[0].id).unwrap(),
            dir.canonicalize().unwrap()
        );
    }

    /// A folder that vanished must not take the rest of the list with it.
    #[test]
    fn restore_skips_roots_that_no_longer_exist() {
        let (dir, registry, _id) = temp_workspace("restore-missing");
        let saved = registry.roots();
        let missing = dir.join("deleted");
        let mut roots = saved.clone();
        roots.insert(0, missing);

        let mut fresh = WorkspaceRegistry::new();
        assert_eq!(fresh.restore(&roots), 1, "only the surviving root counts");
        assert_eq!(fresh.list().len(), 1);
    }

    #[test]
    fn adding_a_file_is_rejected() {
        let dir = std::env::temp_dir().join(format!("minds-ws-file-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("x.txt");
        fs::write(&file, b"x").unwrap();
        let mut registry = WorkspaceRegistry::new();
        assert!(matches!(
            registry.add(&file),
            Err(WorkspaceError::InvalidPath { .. })
        ));
    }

    #[test]
    fn a_listing_puts_directories_first_and_skips_ignored_ones() {
        let (_dir, registry, id) = temp_workspace("listing");
        let listing = registry.list_dir(&id, "").unwrap();
        let names: Vec<&str> = listing
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["src", "README.md"]);
        assert!(!names.contains(&"node_modules"));
    }

    #[test]
    fn entries_carry_workspace_relative_paths() {
        let (_dir, registry, id) = temp_workspace("relative");
        let listing = registry.list_dir(&id, "src").unwrap();
        assert_eq!(listing.entries[0].path, "src/main.rs");
        assert_eq!(listing.path, "src");
    }

    #[test]
    fn absolute_paths_are_rejected() {
        assert!(matches!(
            normalise_relative("/etc/passwd"),
            Err(WorkspaceError::InvalidPath { .. })
        ));
        assert!(matches!(
            normalise_relative("C:\\Windows"),
            Err(WorkspaceError::InvalidPath { .. })
        ));
    }

    #[test]
    fn parent_directory_steps_are_rejected() {
        assert!(matches!(
            normalise_relative("../secret"),
            Err(WorkspaceError::EscapesWorkspace { .. })
        ));
        assert!(matches!(
            normalise_relative("src/../../secret"),
            Err(WorkspaceError::EscapesWorkspace { .. })
        ));
    }

    #[test]
    fn a_leading_dot_slash_is_normalised_away() {
        assert_eq!(normalise_relative("./src/main.rs").unwrap(), "src/main.rs");
        assert_eq!(normalise_relative("").unwrap(), "");
    }

    #[test]
    fn reading_a_file_returns_its_text() {
        let (_dir, registry, id) = temp_workspace("read");
        assert_eq!(
            registry.read_file(&id, "README.md", 1_000_000).unwrap(),
            "# hello"
        );
    }

    #[test]
    fn reading_outside_the_workspace_is_refused() {
        let (_dir, registry, id) = temp_workspace("escape");
        assert!(matches!(
            registry.read_file(&id, "../outside.txt", 1_000_000),
            Err(WorkspaceError::EscapesWorkspace { .. })
        ));
    }

    #[test]
    fn a_file_over_the_limit_is_refused_with_the_size_named() {
        let (_dir, registry, id) = temp_workspace("limit");
        let error = registry.read_file(&id, "README.md", 2).unwrap_err();
        match error {
            WorkspaceError::InvalidPath { reason, .. } => assert!(reason.contains("exceeds")),
            other => panic!("expected a size error, got {other:?}"),
        }
    }

    #[test]
    fn a_binary_file_is_refused_rather_than_mangled() {
        let (dir, registry, id) = temp_workspace("binary");
        fs::write(dir.join("blob.bin"), [0xff, 0xfe, 0x00]).unwrap();
        let error = registry.read_file(&id, "blob.bin", 1_000_000).unwrap_err();
        match error {
            WorkspaceError::InvalidPath { reason, .. } => assert!(reason.contains("UTF-8")),
            other => panic!("expected a UTF-8 error, got {other:?}"),
        }
    }

    #[test]
    fn reading_a_directory_is_refused() {
        let (_dir, registry, id) = temp_workspace("dir-read");
        assert!(matches!(
            registry.read_file(&id, "src", 1_000_000),
            Err(WorkspaceError::InvalidPath { .. })
        ));
        assert!(matches!(
            registry.read_file(&id, "", 1_000_000),
            Err(WorkspaceError::InvalidPath { .. })
        ));
    }

    #[test]
    fn an_unknown_workspace_is_reported() {
        let registry = WorkspaceRegistry::new();
        assert_eq!(
            registry.list_dir("nope", "").unwrap_err(),
            WorkspaceError::UnknownWorkspace
        );
    }

    #[test]
    fn listing_inside_a_subdirectory_uses_the_subdirectory_path() {
        let (_dir, registry, id) = temp_workspace("subdir");
        let listing = registry.list_dir(&id, "src/").unwrap();
        assert_eq!(listing.path, "src");
        assert_eq!(listing.entries.len(), 1);
    }

    #[test]
    fn writing_a_file_replaces_its_contents() {
        let (_dir, registry, id) = temp_workspace("write");
        registry.write_file(&id, "README.md", "# changed").unwrap();
        assert_eq!(
            registry.read_file(&id, "README.md", 1024).unwrap(),
            "# changed"
        );
    }

    /// Saving must not become a way out of the workspace.
    #[test]
    fn writing_outside_the_workspace_is_refused() {
        let (_dir, registry, id) = temp_workspace("write-escape");
        assert!(matches!(
            registry.write_file(&id, "../outside.txt", "x"),
            Err(WorkspaceError::EscapesWorkspace { .. })
        ));
        assert!(matches!(
            registry.write_file(&id, "/etc/passwd", "x"),
            Err(WorkspaceError::InvalidPath { .. })
        ));
    }

    /// A save only replaces an existing file; it never creates one.
    #[test]
    fn writing_a_missing_file_is_refused() {
        let (_dir, registry, id) = temp_workspace("write-missing");
        assert!(matches!(
            registry.write_file(&id, "nope.txt", "x"),
            Err(WorkspaceError::Io(_))
        ));
    }

    /// A directory is not a file, even though the path is inside the workspace.
    #[test]
    fn writing_over_a_directory_is_refused() {
        let (_dir, registry, id) = temp_workspace("write-dir");
        assert!(matches!(
            registry.write_file(&id, "src", "x"),
            Err(WorkspaceError::InvalidPath { .. })
        ));
    }

    #[test]
    fn an_absolute_path_is_placed_in_its_workspace() {
        let (dir, registry, id) = temp_workspace("locate");
        let (found, relative) = registry.locate(&dir.join("src/main.rs")).unwrap();
        assert_eq!(found, id);
        assert_eq!(relative, "src/main.rs");
    }

    /// A tool may name a file it is about to create; it still has to be placed.
    #[test]
    fn a_path_that_does_not_exist_yet_is_still_placed() {
        let (dir, registry, id) = temp_workspace("locate-missing");
        let (found, relative) = registry.locate(&dir.join("src/new-file.rs")).unwrap();
        assert_eq!(found, id);
        assert_eq!(relative, "src/new-file.rs");
    }

    #[test]
    fn the_workspace_root_itself_resolves_to_an_empty_relative_path() {
        let (dir, registry, id) = temp_workspace("locate-root");
        let (found, relative) = registry.locate(&dir).unwrap();
        assert_eq!(found, id);
        assert_eq!(relative, "");
    }

    /// Outside every open folder means "no workspace", never a nearest guess.
    #[test]
    fn a_path_outside_every_workspace_is_not_placed() {
        let (_dir, registry, _id) = temp_workspace("locate-outside");
        let elsewhere =
            std::env::temp_dir().join(format!("minds-ws-outside-{}", std::process::id()));
        let _ = fs::create_dir_all(&elsewhere);
        assert!(registry.locate(&elsewhere.join("file.txt")).is_none());
    }
}
