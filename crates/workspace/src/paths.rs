use super::*;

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
pub(super) fn resolve_inside(root: &Path, relative: &str) -> Result<PathBuf, WorkspaceError> {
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

pub(super) fn contains(root: &Path, candidate: &Path) -> bool {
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
pub(super) fn resolve_existing(path: &Path) -> Option<PathBuf> {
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
