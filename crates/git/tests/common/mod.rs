//! Self-contained Git fixture. It never operates on the developer checkout.
use std::path::Path;
use std::process::Command;

pub fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git available");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn scratch_repo(name: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new().prefix(name).tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-b", "main"]);
    git(root, &["config", "user.email", "probe@example.com"]);
    git(root, &["config", "user.name", "probe"]);
    git(root, &["config", "commit.gpgsign", "false"]);
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    git(root, &["add", "--", "a.txt"]);
    git(root, &["commit", "-m", "init"]);
    dir
}
