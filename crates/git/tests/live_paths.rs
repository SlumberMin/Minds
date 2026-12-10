//! End-to-end probe against a real repository with spaces, renames and a
//! subdirectory workspace in its paths. Skipped unless `MINDS_GIT_PROBE_DIR`
//! points at one; kept `#[ignore]` like the other live tests, because CI has
//! no fixture repository.
//!
//! Expected state of the probe repository (any commit history):
//! - a staged rename ending up at `plain.txt` (similarity score `R100`),
//! - a modified `two words/file with space.txt`,
//! - a committed, untouched `module/part.txt`.

#[test]
#[ignore]
fn paths_with_spaces_and_renames_round_trip() {
    let dir = std::path::PathBuf::from(
        std::env::var("MINDS_GIT_PROBE_DIR").expect("set MINDS_GIT_PROBE_DIR"),
    );
    assert!(dir.is_dir(), "probe directory must exist");

    let state = minds_git::status(&dir).expect("status");
    let names: Vec<&str> = state.changes.iter().map(|c| c.path.as_str()).collect();
    assert!(
        names.contains(&"plain.txt"),
        "rename path parsed without its similarity score: {names:?}"
    );
    let rename = state
        .changes
        .iter()
        .find(|c| c.path == "plain.txt")
        .expect("rename present");
    assert_eq!(
        rename.original_path.as_deref(),
        Some("plain-renamed.txt"),
        "the extra path record is consumed as the original"
    );
    assert!(
        names.contains(&"two words/file with space.txt"),
        "spaced path parsed whole: {names:?}"
    );

    // A clean (committed, unstaged, unmodified) tracked file has an empty
    // diff, not one giant added hunk.
    let clean = minds_git::diff(&dir, "module/part.txt").expect("diff of a clean file");
    assert_eq!(
        clean, "",
        "a clean tracked file is not rendered as additions"
    );

    // Staging a spaced path from the workspace root stages exactly that file.
    minds_git::stage(&dir, &["two words/file with space.txt".into()]).expect("stage");
    let after = minds_git::status(&dir).expect("status after stage");
    let spaced = after
        .changes
        .iter()
        .find(|c| c.path == "two words/file with space.txt")
        .expect("spaced file still listed");
    assert_eq!(spaced.index, 'M', "staged after git add");
}

/// The same probe against a workspace that is a subdirectory of the
/// repository: paths arrive already workspace-relative and pathspecs must not
/// be prefixed a second time. Point `MINDS_GIT_PROBE_DIR` at `<repo>/module`
/// of a repository where `module/part.txt` is modified.
#[test]
#[ignore]
fn a_subdirectory_workspace_stages_without_double_prefix() {
    let dir = std::path::PathBuf::from(
        std::env::var("MINDS_GIT_PROBE_DIR").expect("set MINDS_GIT_PROBE_DIR"),
    );
    assert!(dir.is_dir(), "probe directory must exist");

    let state = minds_git::status(&dir).expect("status");
    let names: Vec<&str> = state.changes.iter().map(|c| c.path.as_str()).collect();
    assert!(
        names.contains(&"part.txt"),
        "workspace-relative, not repo-relative, and not flagged outside: {names:?}"
    );
    let change = state
        .changes
        .iter()
        .find(|c| c.path == "part.txt")
        .expect("the module change");
    assert!(
        !change.outside_workspace,
        "a change inside the workspace is not marked outside"
    );

    // The regression: staging `part.txt` used to build the pathspec
    // `module/part.txt`, which under `-C module` resolves to
    // `module/module/part.txt` and fails.
    minds_git::stage(&dir, &["part.txt".into()]).expect("stage from a subdirectory workspace");
}
