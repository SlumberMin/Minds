//! Exercise the write operations in fresh, isolated repositories.

mod common;
use common::scratch_repo;
use std::process::Command;

#[test]
fn stage_commit_roundtrip_reports_the_new_commit() {
    let temp = scratch_repo("stage_commit");
    let root = temp.path();
    std::fs::write(root.join("a.txt"), "changed\n").expect("write file");
    std::fs::write(root.join("b.txt"), "new\n").expect("write file");

    let state = minds_git::status(root).expect("status");
    assert_eq!(state.changes.len(), 2, "one modified, one untracked");

    minds_git::stage(root, &["a.txt".to_string(), "b.txt".to_string()]).expect("stage");
    let state = minds_git::status(root).expect("status after stage");
    assert!(state.changes.iter().all(|change| change.staged));

    let summary = minds_git::commit(root, "write-path probe").expect("commit");
    assert!(summary.split(' ').next().is_some(), "short hash present");
    assert!(summary.contains("write-path probe"), "subject present");

    let state = minds_git::status(root).expect("status after commit");
    assert!(state.changes.is_empty(), "worktree clean after commit");
}

#[test]
fn unstage_keeps_the_worktree_edit() {
    let temp = scratch_repo("unstage");
    let root = temp.path();
    std::fs::write(root.join("a.txt"), "changed\n").expect("write file");

    minds_git::stage(root, &["a.txt".to_string()]).expect("stage");
    let state = minds_git::status(root).expect("status");
    assert!(state.changes[0].staged);

    minds_git::unstage(root, &["a.txt".to_string()]).expect("unstage");
    let state = minds_git::status(root).expect("status");
    assert!(!state.changes[0].staged, "index back to HEAD");
    let text = std::fs::read_to_string(root.join("a.txt")).expect("read worktree file");
    assert_eq!(text, "changed\n", "worktree edit untouched");
}

#[test]
fn an_empty_message_is_rejected_without_touching_the_repo() {
    let temp = scratch_repo("empty_message");
    let root = temp.path();
    std::fs::write(root.join("a.txt"), "changed\n").expect("write file");
    minds_git::stage(root, &["a.txt".to_string()]).expect("stage");

    let result = minds_git::commit(root, "   ");
    assert!(result.is_err(), "empty message rejected");
    let state = minds_git::status(root).expect("status");
    assert_eq!(state.changes.len(), 1, "staged change still pending");
}

#[test]
fn discard_restores_tracked_files_and_refuses_untracked_ones() {
    let temp = scratch_repo("discard");
    let root = temp.path();
    std::fs::write(root.join("a.txt"), "edited\n").expect("edit");
    minds_git::discard(root, &["a.txt".to_string()]).expect("discard tracked");
    // core.autocrlf may turn the checked-out line ending into CRLF on Windows.
    let restored = std::fs::read_to_string(root.join("a.txt")).expect("read");
    assert_eq!(restored.replace("\r\n", "\n"), "hello\n");
    std::fs::write(root.join("new.txt"), "x").expect("write");
    assert!(minds_git::discard(root, &["new.txt".to_string()]).is_err());
    assert!(root.join("new.txt").exists());
}

#[test]
fn switching_branches_requires_a_clean_tree() {
    let temp = scratch_repo("switch");
    let root = temp.path();
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .expect("git");
    };
    git(&["branch", "feature"]);
    assert!(
        minds_git::branches(root)
            .expect("branches")
            .contains(&"feature".to_string())
    );
    std::fs::write(root.join("a.txt"), "dirty\n").expect("edit");
    assert!(minds_git::switch_branch(root, "feature").is_err());
    minds_git::discard(root, &["a.txt".to_string()]).expect("discard");
    minds_git::switch_branch(root, "feature").expect("switch");
    assert_eq!(
        minds_git::status(root).expect("status").branch.as_deref(),
        Some("feature")
    );
    assert!(minds_git::switch_branch(root, "--orphan").is_err());
}
