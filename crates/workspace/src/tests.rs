use super::*;
use std::fs;

fn temp_workspace(name: &str) -> (PathBuf, WorkspaceRegistry, String) {
    let dir = std::env::temp_dir().join(format!("minds-workspace-{}-{name}", std::process::id()));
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
    let elsewhere = std::env::temp_dir().join(format!("minds-ws-outside-{}", std::process::id()));
    let _ = fs::create_dir_all(&elsewhere);
    assert!(registry.locate(&elsewhere.join("file.txt")).is_none());
}
