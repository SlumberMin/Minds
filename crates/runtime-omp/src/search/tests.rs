use super::*;
use minds_runtime::prompt::wrap;
use serde_json::json;

fn line(id: &str, role: &str, text: &str) -> String {
    json!({"type":"message","id":id,"timestamp":"2026-01-01T00:00:00Z",
        "message":{"role":role,"content":[{"type":"text","text":text}]}})
    .to_string()
}

fn search(lines: &[String], needle: &str) -> Vec<SearchHit> {
    let mut budget = MAX_SCANNED_BYTES;
    let mut out = Vec::new();
    search_lines(
        "s1",
        lines.iter().map(String::as_str),
        needle,
        &mut budget,
        &mut out,
    );
    out
}

#[test]
fn finds_a_match_and_reports_where() {
    let hits = search(
        &[line("e1", "user", "let us discuss compaction")],
        "compaction",
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].entry_id, "e1");
    assert_eq!(hits[0].role, "user");
    assert!(hits[0].excerpt.contains("compaction"));
}

#[test]
fn internal_text_never_matches_or_appears_around_a_real_hit() {
    let raw = "看看🦀 Build 错误";
    let encoded = wrap("内部指引 Build", raw);
    let entries = [
        line("blocks", "user", &encoded),
        json!({"type":"message","id":"plain","message":{"role":"user","content":encoded}})
            .to_string(),
    ];
    for needle in ["内部指引", "[minds:1:"] {
        assert!(search(&entries, needle).is_empty());
    }
    let hits = search(&entries, "build");
    assert_eq!(hits.len(), 2);
    for hit in hits {
        assert_eq!(hit.excerpt, raw);
        assert_eq!(hit.match_at, 4);
    }
}

#[test]
fn legacy_guidance_is_hidden_but_user_pasted_tags_and_assistant_quotes_survive() {
    let old = "<task-contract>\n任务类型：review\n目标：你好\n完成前必须有证据的声明：FileChanged\n工具调用预算：40 次\n时间预算：15 分钟\n</task-contract>\n\n你好";
    let pasted = "<task-contract>用户粘贴</task-contract>";
    let entries = [
        line("legacy", "user", old),
        line("pasted", "user", pasted),
        line("quoted", "assistant", old),
    ];
    let hits = search(&entries, "task-contract");
    assert_eq!(
        hits.iter().map(|h| h.entry_id.as_str()).collect::<Vec<_>>(),
        ["pasted", "quoted"]
    );
    assert_eq!(hits[0].excerpt, pasted);
    assert_eq!(search(&entries, "你好")[0].excerpt, "你好");
}

#[test]
fn raw_json_escapes_do_not_hide_user_text_or_make_attachment_data_searchable() {
    let entries = [r#"{"type":"message","id":"e","message":{"role":"user","content":[{"type":"image","data":"hidden-data"},{"type":"text","text":"\u4f60\u597d \"构建\""}]}}"#.to_owned()];
    assert!(search(&entries, "hidden-data").is_empty());
    let hits = search(&entries, "你好 \"构建\"");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].excerpt, "你好 \"构建\"");
}

#[test]
fn unicode_lowercase_expansion_keeps_the_hit_on_the_original_character() {
    let hits = search(&[line("u", "user", &wrap("内部", "İ 任务 ABC"))], "abc");
    assert_eq!(hits[0].excerpt.chars().nth(hits[0].match_at), Some('A'));
}

// The matching rule the reference implementations share: substring, so a
// partial word finds it, and case does not matter.
#[test]
fn matches_a_substring_case_insensitively() {
    assert!(matches("Running Compaction now", "compaction"));
    assert!(matches("compact", "comp"));
    assert!(!matches("nothing here", "compaction"));
}

// Chinese has no word boundaries, so substring is the only rule that works.
#[test]
fn finds_a_chinese_substring() {
    let hits = search(&[line("e1", "assistant", "先做上下文压缩再继续")], "压缩");
    assert_eq!(hits.len(), 1);
}

#[test]
fn skips_records_that_are_not_messages() {
    let header = r#"{"type":"session","id":"s"}"#.to_string();
    let hits = search(&[header, line("e1", "user", "compaction")], "compaction");
    assert_eq!(hits.len(), 1);
}

/// Tool results are not what a person searches for; including them would
/// bury the answer under command output.
#[test]
fn skips_tool_results() {
    let tool = line("e1", "toolResult", "compaction output");
    assert!(search(&[tool], "compaction").is_empty());
}

#[test]
fn survives_a_malformed_line() {
    let hits = search(
        &["{ not json".to_string(), line("e1", "user", "compaction")],
        "compaction",
    );
    assert_eq!(hits.len(), 1);
}

#[test]
fn stops_at_the_result_limit() {
    let lines: Vec<String> = (0..(MAX_RESULTS + 10))
        .map(|index| line(&format!("e{index}"), "user", "compaction"))
        .collect();
    assert_eq!(search(&lines, "compaction").len(), MAX_RESULTS);
}

/// The budget is what keeps a pathological session from turning a search into
/// a freeze.
#[test]
fn stops_when_the_budget_runs_out() {
    let mut budget = 10u64;
    let mut out = Vec::new();
    let lines = [
        line("e1", "user", "compaction"),
        line("e2", "user", "compaction"),
    ];
    search_lines(
        "s1",
        lines.iter().map(String::as_str),
        "compaction",
        &mut budget,
        &mut out,
    );
    assert!(out.len() <= 1);
    assert_eq!(budget, 0);
}

#[test]
fn excerpt_cuts_around_the_match_with_ellipses() {
    let text = format!("{}needle{}", "左".repeat(60), "右".repeat(60));
    let (excerpt, at) = excerpt(&text, "needle", 10);
    assert!(excerpt.starts_with('…'));
    assert!(excerpt.ends_with('…'));
    assert_eq!(excerpt.chars().nth(at), Some('n'));
}

#[test]
fn excerpt_of_a_short_text_has_no_ellipses() {
    let (excerpt, at) = excerpt("a needle here", "needle", 20);
    assert!(!excerpt.starts_with('…'));
    assert_eq!(excerpt.chars().nth(at), Some('n'));
}
