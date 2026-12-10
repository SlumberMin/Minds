//! End-to-end check of the staging and commit write path against a real git.
//!
//! Ignored by default: the unit tests above cover parsers without a git
//! binary. Run with
//! `cargo test -p minds-git --test live_write -- --ignored --nocapture`.
//!
//! The write functions are one `run(...)` call each, but `run` is where every
//! environment hazard lives (verbatim Windows paths, `GIT_TERMINAL_PROMPT`,
//! stderr extraction), so a real round-trip is the only honest probe.

use std::path::Path;
use std::process::Command;

/// A throwaway repository with one commit, fresh per run.
fn scratch_repo(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("minds_live_git_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create scratch dir");
    let init = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .expect("git available");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    init(&["init", "-b", "main"]);
    init(&["config", "user.email", "probe@example.com"]);
    init(&["config", "user.name", "probe"]);
    std::fs::write(root.join("a.txt"), "hello\n").expect("write file");
    init(&["add", "--", "a.txt"]);
    init(&["commit", "-m", "init"]);
    root
}

#[test]
#[ignore = "needs git and a writable temp directory"]
fn stage_commit_roundtrip_reports_the_new_commit() {
    let root = scratch_repo("stage_commit");
    std::fs::write(root.join("a.txt"), "changed\n").expect("write file");
    std::fs::write(root.join("b.txt"), "new\n").expect("write file");

    let state = minds_git::status(&root).expect("status");
    assert_eq!(state.changes.len(), 2, "one modified, one untracked");

    minds_git::stage(&root, &["a.txt".to_string(), "b.txt".to_string()]).expect("stage");
    let state = minds_git::status(&root).expect("status after stage");
    assert!(state.changes.iter().all(|change| change.staged));

    let summary = minds_git::commit(&root, "write-path probe").expect("commit");
    assert!(summary.split(' ').next().is_some(), "short hash present");
    assert!(summary.contains("write-path probe"), "subject present");

    let state = minds_git::status(&root).expect("status after commit");
    assert!(state.changes.is_empty(), "worktree clean after commit");
}

#[test]
#[ignore = "needs git and a writable temp directory"]
fn unstage_keeps_the_worktree_edit() {
    let root = scratch_repo("unstage");
    std::fs::write(root.join("a.txt"), "changed\n").expect("write file");

    minds_git::stage(&root, &["a.txt".to_string()]).expect("stage");
    let state = minds_git::status(&root).expect("status");
    assert!(state.changes[0].staged);

    minds_git::unstage(&root, &["a.txt".to_string()]).expect("unstage");
    let state = minds_git::status(&root).expect("status");
    assert!(!state.changes[0].staged, "index back to HEAD");
    let text = std::fs::read_to_string(Path::new(&root).join("a.txt")).expect("read worktree file");
    assert_eq!(text, "changed\n", "worktree edit untouched");
}

#[test]
#[ignore = "needs git and a writable temp directory"]
fn an_empty_message_is_rejected_without_touching_the_repo() {
    let root = scratch_repo("empty_message");
    std::fs::write(root.join("a.txt"), "changed\n").expect("write file");
    minds_git::stage(&root, &["a.txt".to_string()]).expect("stage");

    let result = minds_git::commit(&root, "   ");
    assert!(result.is_err(), "empty message rejected");
    let state = minds_git::status(&root).expect("status");
    assert_eq!(state.changes.len(), 1, "staged change still pending");
}

#[test]
#[ignore = "needs a git binary"]
fn discard_restores_tracked_files_and_refuses_untracked_ones() {
    let root = scratch_repo("discard");
    std::fs::write(root.join("a.txt"), "edited\n").expect("edit");
    minds_git::discard(&root, &["a.txt".to_string()]).expect("discard tracked");
    // core.autocrlf may turn the checked-out line ending into CRLF on Windows.
    let restored = std::fs::read_to_string(root.join("a.txt")).expect("read");
    assert_eq!(restored.replace("\r\n", "\n"), "hello\n");
    std::fs::write(root.join("new.txt"), "x").expect("write");
    assert!(minds_git::discard(&root, &["new.txt".to_string()]).is_err());
    assert!(root.join("new.txt").exists());
    let _ = std::fs::remove_dir_all(&root);
    let _: &Path = &root;
}

#[test]
#[ignore = "needs a git binary"]
fn switching_branches_requires_a_clean_tree() {
    let root = scratch_repo("switch");
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .expect("git");
    };
    git(&["branch", "feature"]);
    assert!(
        minds_git::branches(&root)
            .expect("branches")
            .contains(&"feature".to_string())
    );
    std::fs::write(root.join("a.txt"), "dirty\n").expect("edit");
    assert!(minds_git::switch_branch(&root, "feature").is_err());
    minds_git::discard(&root, &["a.txt".to_string()]).expect("discard");
    minds_git::switch_branch(&root, "feature").expect("switch");
    assert_eq!(
        minds_git::status(&root).expect("status").branch.as_deref(),
        Some("feature")
    );
    assert!(minds_git::switch_branch(&root, "--orphan").is_err());
    let _ = std::fs::remove_dir_all(&root);
}
