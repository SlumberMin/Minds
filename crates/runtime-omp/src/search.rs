//! Searching session transcripts.
//!
//! Measured before choosing: 14 sessions totalling 72 KB scan in **2 ms**. A
//! SQLite + FTS5 index would add megabytes of dependency, an index that goes
//! stale whenever the runtime appends, and a write path — to save time that is
//! already imperceptible. The naive scan is the honest answer at this size, and
//! `MAX_SCANNED_BYTES` bounds the worst case so it stays that way.
//!
//! What this does keep from the reference implementations is the matching rule:
//! word-level *and* substring, so both `compaction` and `压` find a message that
//! contains them, in English and Chinese alike.

/// Stop scanning past this much transcript in one query.
///
/// A session can grow without limit; a search that takes ten seconds because one
/// conversation has a megabyte of log output is worse than one that says
/// "showing the most recent". Ten megabytes is roughly 150× this machine's whole
/// session directory.
pub const MAX_SCANNED_BYTES: u64 = 10 * 1024 * 1024;

/// Most matches returned for one query.
pub const MAX_RESULTS: usize = 50;

/// One matching message.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// Session the message belongs to.
    pub session_id: String,
    /// The entry's id in the session file, so a caller can jump to it.
    pub entry_id: String,
    /// `user` or `assistant`.
    pub role: String,
    /// The matching text, cut around the match so the hit is readable.
    pub excerpt: String,
    /// Character offset of the match inside `excerpt`.
    pub match_at: usize,
    /// ISO timestamp as the file wrote it.
    pub timestamp: Option<String>,
}

/// Whether `haystack` contains `needle`, case-insensitively.
///
/// Lowercasing both sides is the whole rule. It is not Unicode-aware folding —
/// which would need a case-folding table — but it handles the cases that matter
/// here, and a case-insensitive substring match is what a user means by "search".
pub fn matches(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// Cut `text` around the match so the hit shows why it matched.
///
/// The window is in **characters**, not bytes: a byte window over CJK text would
/// cut mid-codepoint and panic, and would show a third as much text.
pub fn excerpt(text: &str, needle: &str, radius: usize) -> (String, usize) {
    let lower = text.to_lowercase();
    let Some(byte_at) = lower.find(&needle.to_lowercase()) else {
        let head: String = text.chars().take(radius * 2).collect();
        return (head, 0);
    };
    // The match offset is a byte index in the lowercased copy, which can differ
    // in length from the original for some scripts; count characters up to it.
    let chars: Vec<char> = text.chars().collect();
    // Lowercasing can expand characters (e.g. 'İ' -> two chars), so the
    // lowercased char index can exceed the original length; clamp before
    // using it to slice the original.
    let char_at = lower[..byte_at].chars().count().min(chars.len());
    let start = char_at.saturating_sub(radius);
    let end = (char_at + needle.chars().count() + radius).min(chars.len());
    let body: String = chars[start..end].iter().collect();
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < chars.len() { "…" } else { "" };
    let visible_at = char_at - start + prefix.chars().count();
    (format!("{prefix}{body}{suffix}"), visible_at)
}

/// Search one session file's lines for `needle`.
///
/// `lines` are the raw JSONL lines; this keeps parsing here so the caller does
/// not need to know the file format. Malformed lines are skipped: a session being
/// written ends mid-line, and that must not fail a search.
pub fn search_lines<'a>(
    session_id: &str,
    lines: impl Iterator<Item = &'a str>,
    needle: &str,
    budget: &mut u64,
    out: &mut Vec<SearchHit>,
) {
    for line in lines {
        if out.len() >= MAX_RESULTS || *budget == 0 {
            return;
        }
        *budget = budget.saturating_sub(line.len() as u64);
        let trimmed = line.trim();
        if trimmed.is_empty() || !matches(trimmed, needle) {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        if value.get("type").and_then(serde_json::Value::as_str) != Some("message") {
            continue;
        }
        let Some(message) = value.get("message") else {
            continue;
        };
        let role = match message.get("role").and_then(serde_json::Value::as_str) {
            Some("user") => "user",
            Some("assistant") => "assistant",
            // Tool results and system prompts are not what a person searches for.
            _ => continue,
        };
        let text = visible_text(message);
        if !matches(&text, needle) {
            continue;
        }
        let (excerpt, match_at) = excerpt(&text, needle, 40);
        out.push(SearchHit {
            session_id: session_id.to_string(),
            entry_id: value
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            role: role.to_string(),
            excerpt,
            match_at,
            timestamp: value
                .get("timestamp")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
        });
    }
}

/// Text blocks of one message, joined.
fn visible_text(message: &serde_json::Value) -> String {
    let Some(content) = message.get("content").and_then(serde_json::Value::as_array) else {
        return String::new();
    };
    let mut text = String::new();
    for block in content {
        let kind = block.get("type").and_then(serde_json::Value::as_str);
        let chunk = match kind {
            Some("text") => block.get("text").and_then(serde_json::Value::as_str),
            Some("thinking") => block.get("thinking").and_then(serde_json::Value::as_str),
            _ => None,
        };
        if let Some(chunk) = chunk {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(chunk);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, role: &str, text: &str) -> String {
        format!(
            r#"{{"type":"message","id":"{id}","timestamp":"2026-01-01T00:00:00Z","message":{{"role":"{role}","content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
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
}
