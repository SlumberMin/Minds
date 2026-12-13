use super::*;
use minds_runtime::prompt::wrap;
use serde_json::json;
use std::io::Write;

struct TempRoot(PathBuf);

impl std::ops::Deref for TempRoot {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp_root(name: &str) -> TempRoot {
    let dir =
        std::env::temp_dir().join(format!("minds-session-index-{}-{name}", std::process::id()));
    fs::create_dir(&dir).expect("create a fresh temp root");
    TempRoot(dir)
}

fn write_session(root: &Path, dir: &str, header: &str, entries: &[&str]) {
    let session_dir = root.join(dir);
    fs::create_dir_all(&session_dir).expect("create session dir");
    let mut file = fs::File::create(session_dir.join("session.jsonl")).expect("create file");
    writeln!(file, "{header}").expect("write header");
    for entry in entries {
        writeln!(file, "{entry}").expect("write entry");
    }
}

const HEADER: &str = r#"{"type":"session","id":"sess-1","timestamp":"2026-12-07T10:00:00Z","cwd":"/repo","title":"First"}"#;

#[test]
fn finds_sessions_and_orders_them_newest_first() {
    let root = temp_root("order");
    write_session(
        &root,
        "a",
        r#"{"type":"session","id":"old","timestamp":"2026-12-01T00:00:00Z","cwd":"/a"}"#,
        &[],
    );
    write_session(
        &root,
        "b",
        r#"{"type":"session","id":"new","timestamp":"2026-12-07T00:00:00Z","cwd":"/b"}"#,
        &[],
    );

    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert_eq!(report.sessions.len(), 2);
    assert_eq!(report.sessions[0].id, "new");
    assert_eq!(report.sessions[1].id, "old");
}

#[test]
fn reads_title_cwd_and_counts_entries() {
    let root = temp_root("fields");
    write_session(
        &root,
        "a",
        HEADER,
        &[
            r#"{"type":"message","role":"user"}"#,
            r#"{"type":"message"}"#,
        ],
    );

    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    let session = &report.sessions[0];
    assert_eq!(session.title.as_deref(), Some("First"));
    assert_eq!(session.cwd, "/repo");
    assert_eq!(session.entry_count, 2);
    assert_eq!(session.malformed_lines, 0);
}

#[test]
fn a_malformed_line_is_counted_not_fatal() {
    let root = temp_root("malformed");
    write_session(&root, "a", HEADER, &[r#"{"ok":true}"#, "not json at all"]);

    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert_eq!(report.sessions.len(), 1);
    assert_eq!(report.sessions[0].malformed_lines, 1);
    // Not a message record, so it does not count toward the row's entries.
    assert_eq!(report.sessions[0].entry_count, 0);
}

#[test]
fn a_file_without_a_session_header_is_skipped() {
    let root = temp_root("noheader");
    write_session(&root, "a", r#"{"type":"not-a-session"}"#, &[]);

    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert!(report.sessions.is_empty());
    assert_eq!(report.skipped, 1);
}

#[test]
fn an_empty_file_is_skipped_without_panicking() {
    let root = temp_root("empty");
    let dir = root.join("a");
    fs::create_dir_all(&dir).unwrap();
    fs::File::create(dir.join("session.jsonl")).unwrap();

    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert!(report.sessions.is_empty());
}

#[test]
fn an_unchanged_file_is_not_re_read() {
    let root = temp_root("cache");
    write_session(&root, "a", HEADER, &[r#"{"ok":true}"#]);

    let mut index = SessionIndex::new();
    let first = index.refresh(&root);
    assert_eq!(first.re_read, 1);
    assert_eq!(first.unchanged, 0);

    let second = index.refresh(&root);
    assert_eq!(second.re_read, 0);
    assert_eq!(second.unchanged, 1);
    assert_eq!(second.sessions.len(), 1);
}

#[test]
fn a_changed_file_is_re_read() {
    let root = temp_root("changed");
    write_session(&root, "a", HEADER, &[]);

    let mut index = SessionIndex::new();
    let _ = index.refresh(&root);

    // Append an entry; the size changes so the cache must miss.
    let path = root.join("a").join("session.jsonl");
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(file, r#"{{"ok":true}}"#).unwrap();

    let report = index.refresh(&root);
    assert_eq!(report.re_read, 1);
    // The appended line is not a message, so the visible count is unchanged.
    assert_eq!(report.sessions[0].entry_count, 0);
}

#[test]
fn a_removed_session_leaves_the_index() {
    let root = temp_root("removed");
    write_session(&root, "a", HEADER, &[]);
    let mut index = SessionIndex::new();
    assert_eq!(index.refresh(&root).sessions.len(), 1);

    fs::remove_dir_all(root.join("a")).unwrap();
    assert_eq!(index.refresh(&root).sessions.len(), 0);
}

#[test]
fn a_missing_root_is_an_empty_index_not_an_error() {
    let mut index = SessionIndex::new();
    let report = index.refresh(Path::new("Z:/definitely/missing/sessions"));
    assert!(report.sessions.is_empty());
}

#[test]
fn unrelated_files_are_counted_as_skipped() {
    let root = temp_root("unrelated");
    fs::write(root.join("notes.txt"), b"hi").unwrap();
    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert!(report.sessions.is_empty());
    assert_eq!(report.skipped, 1);
}

#[test]
fn derives_a_title_from_the_first_user_message() {
    let root = temp_root("derive");
    write_session(
        &root,
        "a",
        HEADER,
        &[
            r#"{"type":"message","message":{"role":"user","content":[{"type":"text","text":"Explain the build"}]}}"#,
            r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"Sure"}]}}"#,
        ],
    );
    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert_eq!(
        report.sessions[0].first_user_text.as_deref(),
        Some("Explain the build")
    );
}

#[test]
fn a_session_without_a_user_message_has_no_derived_title() {
    let root = temp_root("noltitle");
    write_session(&root, "a", HEADER, &[r#"{"type":"model_change"}"#]);
    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    assert!(report.sessions[0].first_user_text.is_none());
}

#[test]
fn a_long_first_message_is_cut_on_a_char_boundary() {
    let root = temp_root("longtitle");
    let long = "很".repeat(200);
    write_session(
        &root,
        "a",
        HEADER,
        &[&format!(
            r#"{{"type":"message","message":{{"role":"user","content":[{{"type":"text","text":"{long}"}}]}}}}"#
        )],
    );
    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    let title = report.sessions[0].first_user_text.as_deref().unwrap();
    assert_eq!(title.chars().count(), 80);
}

#[test]
fn first_user_text_is_restored_before_truncation_and_caching() {
    let root = temp_root("visible-title");
    let raw = format!("看一下{}", "文🦀".repeat(70));
    let encoded = wrap(&"私有指引".repeat(50), &raw);
    let header = r#"{"type":"session","id":"s","cwd":"/test","timestamp":"t"}"#;
    let message = json!({"type":"message","message":{"role":"user","content":[
        {"type":"image","data":"dA=="},
        {"type":"text","text":encoded}
    ]}});
    write_session(
        &root,
        "a",
        header,
        &[
            r#"{"type":"message","message":{"role":"assistant","content":"skip"}}"#,
            &message.to_string(),
        ],
    );
    let mut index = SessionIndex::new();
    let expected: String = raw.chars().take(80).collect();
    for unchanged in [0, 1] {
        let report = index.refresh(&root);
        assert_eq!(report.unchanged, unchanged);
        let summary = &report.sessions[0];
        assert_eq!(summary.first_user_text.as_ref(), Some(&expected));
        assert_eq!(summary.entry_count, 2);
        assert!(summary.title.is_none());
    }
}

#[test]
fn string_messages_and_legacy_contracts_produce_readable_titles() {
    let root = temp_root("string-title");
    let pasted = "<task-contract>用户粘贴</task-contract>";
    let old = "<task-contract>\n任务类型：review\n目标：你好\n完成前必须有证据的声明：FileChanged\n工具调用预算：40 次\n时间预算：15 分钟\n</task-contract>\n\n你好";
    for (id, text) in [
        ("a", wrap("内部", pasted)),
        ("b", old.to_owned()),
        ("c", pasted.to_owned()),
    ] {
        let header = json!({"type":"session","id":id,"cwd":"/test","timestamp":id,"title":pasted});
        let msg = json!({"type":"message","message":{"role":"user","content":text}});
        write_session(&root, id, &header.to_string(), &[&msg.to_string()]);
    }
    let report = SessionIndex::new().refresh(&root);
    assert_eq!(report.sessions.len(), 3);
    for summary in report.sessions {
        assert_eq!(summary.title.as_deref(), Some(pasted));
        let expected = if summary.id == "b" { "你好" } else { pasted };
        assert_eq!(summary.first_user_text.as_deref(), Some(expected));
    }
}

#[test]
fn a_header_carrying_an_entire_augmented_prompt_only_displays_the_original() {
    let header = json!({"type":"session","id":"s","cwd":"/test","timestamp":"t",
        "title":wrap("内部","原文")});
    assert_eq!(
        parse_header(&header.to_string()).unwrap().title.as_deref(),
        Some("原文")
    );
}

#[test]
fn a_header_missing_required_fields_is_rejected() {
    assert!(parse_header(r#"{"type":"session","id":"x"}"#).is_none());
    assert!(parse_header(HEADER).is_some());
}

#[test]
fn every_session_file_in_a_directory_is_listed() {
    let root = temp_root("many-per-dir");
    let dir = root.join("cwd");
    fs::create_dir_all(&dir).expect("dir");
    for name in ["1_a.jsonl", "2_b.jsonl", "session.jsonl", "notes.txt"] {
        fs::write(dir.join(name), "").expect("write");
    }
    let names: Vec<String> = session_files(&dir)
        .iter()
        .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
        .collect();
    assert_eq!(names, vec!["1_a.jsonl", "2_b.jsonl", "session.jsonl"]);
}

#[test]
fn historical_header_without_cwd_does_not_inherit_an_unrelated_project() {
    let old = r#"{"type":"session","id":"old","timestamp":"2026-12-01T00:00:00Z"}"#;
    let header = parse_header(old).unwrap();
    assert_eq!(header.id, "old");
    assert!(header.cwd.is_empty());
    assert!(parse_header(r#"{"type":"session","id":"old","timestamp":"t","cwd":12}"#).is_none());
}
