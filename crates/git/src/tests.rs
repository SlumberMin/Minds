use super::*;

/// Captured shape of `git status --porcelain=v2 --branch -z`.
#[test]
fn parses_branch_headers_and_a_modified_file() {
    // `\0` then a leading `1` would read as an octal escape, so the records
    // are joined instead of written as one literal.
    let records = [
        "# branch.oid 1234567",
        "# branch.head main",
        "# branch.upstream origin/main",
        "# branch.ab +2 -1",
        "# stash 3",
        "1 .M N... 100644 100644 100644 abc def src/main.rs",
    ];
    let raw = format!("{}\0", records.join("\0"));
    let state = parse_status(&raw);
    assert_eq!(state.branch.as_deref(), Some("main"));
    assert_eq!(state.head.as_deref(), Some("1234567"));
    assert_eq!(state.upstream.as_deref(), Some("origin/main"));
    assert_eq!(state.ahead, 2);
    assert_eq!(state.behind, 1);
    assert_eq!(state.stash_count, 3);
    assert_eq!(state.changes.len(), 1);
    assert_eq!(state.changes[0].path, "src/main.rs");
    assert_eq!(state.changes[0].index, '.');
    assert_eq!(state.changes[0].worktree, 'M');
    assert!(!state.changes[0].staged);
}

#[test]
fn a_staged_change_reports_staged() {
    let raw = "1 M. N... 100644 100644 100644 abc def README.md\0";
    let state = parse_status(raw);
    assert!(state.changes[0].staged);
    assert_eq!(state.changes[0].index, 'M');
}

#[test]
fn an_untracked_file_is_marked_untracked() {
    let raw = "? notes.txt\0";
    let state = parse_status(raw);
    assert!(state.changes[0].untracked);
    assert_eq!(state.changes[0].path, "notes.txt");
}

/// A rename carries the original path as a second record; reading it as a
/// change of its own would invent a file.
#[test]
fn a_rename_consumes_its_original_path() {
    let raw = "2 R. N... 100644 100644 100644 abc def R100 new/name.rs\0old/name.rs\0? other.txt\0";
    let state = parse_status(raw);
    assert_eq!(state.changes.len(), 2);
    assert_eq!(state.changes[0].path, "new/name.rs");
    assert_eq!(
        state.changes[0].original_path.as_deref(),
        Some("old/name.rs")
    );
    assert_eq!(state.changes[1].path, "other.txt");
}

/// A rename record has one more field than an ordinary one — the
/// similarity score (`R100`) sits between the hashes and the path. Taking
/// the path by position read the score as a file name.
#[test]
fn a_rename_skips_its_similarity_score() {
    let raw = "2 R. N... 100644 100644 100644 abc def R100 renamed.txt\0original.txt\0";
    let state = parse_status(raw);
    assert_eq!(state.changes.len(), 1);
    assert_eq!(state.changes[0].path, "renamed.txt");
    assert_eq!(
        state.changes[0].original_path.as_deref(),
        Some("original.txt")
    );
}
/// A path may contain spaces. It is the last field on the record, so it
/// must be taken from the right — splitting from the left truncated
/// "two words/file.txt" to "two".
#[test]
fn a_path_with_spaces_survives() {
    let raw = "1 .M N... 100644 100644 100644 abc def two words/file with space.txt\0";
    let state = parse_status(raw);
    assert_eq!(state.changes.len(), 1);
    assert_eq!(state.changes[0].path, "two words/file with space.txt");
}

/// An unmerged record carries three modes and three hashes before the
/// path — one more hash than the ordinary form. Counting them like a `1`
/// record read a hash as the file name.
#[test]
fn an_unmerged_record_skips_its_third_stage() {
    let raw = "u AA N... 100644 100644 100644 100644 abc def ghi merged/topic.txt\0";
    let state = parse_status(raw);
    assert_eq!(state.changes.len(), 1);
    assert_eq!(state.changes[0].path, "merged/topic.txt");
    assert_eq!(state.changes[0].index, 'A');
    assert_eq!(state.changes[0].worktree, 'A');
}

/// An untracked path may also contain spaces; the whole record body is
/// the path.
#[test]
fn an_untracked_path_with_spaces_survives() {
    let raw = "? new documents/first draft.txt\0";
    let state = parse_status(raw);
    assert_eq!(state.changes[0].path, "new documents/first draft.txt");
    assert!(state.changes[0].untracked);
}

#[test]
fn a_detached_head_has_no_branch() {
    let raw = "# branch.oid abc\0# branch.head (detached)\0";
    let state = parse_status(raw);
    assert!(state.detached);
    assert!(state.branch.is_none());
}

#[test]
fn an_unborn_repository_is_recognised() {
    let raw = "# branch.oid (initial)\0# branch.head main\0? first.txt\0";
    let state = parse_status(raw);
    assert!(state.unborn);
    assert!(state.head.is_none());
    assert_eq!(state.branch.as_deref(), Some("main"));
}

/// `status -z` paths are repository-relative; a subdirectory workspace
/// rebases them so the file tree can address the same file.
#[test]
fn a_subdirectory_workspace_change_is_rebased_into_workspace_space() {
    let raw = "1 .M N... 100644 100644 100644 abc def module/part.txt\0";
    let state = parse_status(raw);
    let rebased = state
        .changes
        .into_iter()
        .map(|change| rebase(change, "module/"))
        .collect::<Vec<_>>();
    assert_eq!(rebased.len(), 1);
    assert_eq!(rebased[0].path, "part.txt");
    assert!(!rebased[0].outside_workspace);
}

/// A change outside the opened folder is still in the index, so a commit
/// from this panel will include it. It must stay visible, marked, rather
/// than being dropped and making the staged count a lie.
#[test]
fn a_change_outside_the_workspace_is_kept_and_marked() {
    let raw = "1 M. N... 100644 100644 100644 abc def other/file.rs\0";
    let state = parse_status(raw);
    let rebased = state
        .changes
        .into_iter()
        .map(|change| rebase(change, "module/"))
        .collect::<Vec<_>>();
    assert_eq!(rebased.len(), 1);
    assert_eq!(
        rebased[0].path, "other/file.rs",
        "repo-relative path is kept"
    );
    assert!(rebased[0].staged);
    assert!(rebased[0].outside_workspace, "the panel must flag it");
}

#[test]
fn parses_worktree_blocks() {
    let raw = "worktree D:/repo\0HEAD abc123\0branch refs/heads/main\0\0worktree D:/repo-feature\0HEAD def456\0branch refs/heads/feature\0locked\0\0";
    let trees = parse_worktrees(raw);
    assert_eq!(trees.len(), 2);
    assert_eq!(trees[0].name, "repo");
    assert_eq!(trees[0].branch.as_deref(), Some("main"));
    assert!(trees[0].main);
    assert_eq!(trees[1].name, "repo-feature");
    assert!(trees[1].locked);
    assert!(!trees[1].main);
}

#[test]
fn a_detached_worktree_reports_no_branch() {
    let raw = "worktree /repo\0HEAD abc\0detached\0\0";
    let trees = parse_worktrees(raw);
    assert!(trees[0].detached);
    assert!(trees[0].branch.is_none());
}
