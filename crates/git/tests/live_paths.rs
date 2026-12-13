//! Real repositories with spaces, renames and a subdirectory workspace.
mod common;
use common::{git, scratch_repo};

fn fixture(tag: &str) -> tempfile::TempDir {
    let tmp = scratch_repo(tag);
    let dir = tmp.path();
    std::fs::create_dir(dir.join("module")).unwrap();
    std::fs::create_dir(dir.join("two words")).unwrap();
    for name in [
        "module/part.txt",
        "two words/file with space.txt",
        "plain-renamed.txt",
    ] {
        std::fs::write(dir.join(name), name).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "fixture"]);
    tmp
}

#[test]
fn paths_with_spaces_and_renames_round_trip() {
    let tmp = fixture("git-spaces");
    let dir = tmp.path();
    git(dir, &["mv", "plain-renamed.txt", "plain.txt"]);
    std::fs::write(dir.join("two words/file with space.txt"), "modified").unwrap();

    let state = minds_git::status(dir).expect("status");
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
    let clean = minds_git::diff(dir, "module/part.txt").expect("diff of a clean file");
    assert_eq!(
        clean, "",
        "a clean tracked file is not rendered as additions"
    );

    // Staging a spaced path from the workspace root stages exactly that file.
    minds_git::stage(dir, &["two words/file with space.txt".into()]).expect("stage");
    let after = minds_git::status(dir).expect("status after stage");
    let spaced = after
        .changes
        .iter()
        .find(|c| c.path == "two words/file with space.txt")
        .expect("spaced file still listed");
    assert_eq!(spaced.index, 'M', "staged after git add");
}

/// The same probe against a workspace that is a subdirectory of the
/// repository: paths arrive already workspace-relative and pathspecs must not
/// be prefixed a second time.
#[test]
fn a_subdirectory_workspace_stages_without_double_prefix() {
    let tmp = fixture("git-module");
    let module = tmp.path().join("module");
    let dir = module.as_path();
    std::fs::write(dir.join("part.txt"), "modified").unwrap();
    let state = minds_git::status(dir).expect("status");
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
    minds_git::stage(dir, &["part.txt".into()]).expect("stage from a subdirectory workspace");
}
