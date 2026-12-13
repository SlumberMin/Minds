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

mod matching;

use serde_json::Value;

use crate::history::file_user_text;
pub use matching::{excerpt, matches};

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
    if needle.is_empty() {
        return;
    }
    let needle = needle.to_lowercase();
    for line in lines {
        if out.len() >= MAX_RESULTS || *budget == 0 {
            return;
        }
        *budget = budget.saturating_sub(line.len() as u64);
        // Inspect only decoded, visible text. Searching the raw JSON misses
        // escaped characters and includes host guidance and attachment data.
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) != Some("message") {
            continue;
        }
        let message = value.get("message").unwrap_or(&value);
        let (role, text) = match message.get("role").and_then(Value::as_str) {
            Some("user") => ("user", file_user_text(message)),
            Some("assistant") => ("assistant", assistant_text(message)),
            _ => continue,
        };
        let Some((excerpt, match_at)) = matching::find_excerpt(&text, &needle, 40) else {
            continue;
        };
        out.push(SearchHit {
            session_id: session_id.to_string(),
            entry_id: value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            role: role.to_string(),
            excerpt,
            match_at,
            timestamp: value
                .get("timestamp")
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }
}

/// Preserve assistant quotes and reasoning verbatim. An assistant can be
/// discussing the same markup that surrounds an augmented user prompt.
fn assistant_text(message: &Value) -> String {
    if let Some(text) = message.get("content").and_then(Value::as_str) {
        return text.to_owned();
    }
    let Some(content) = message.get("content").and_then(Value::as_array) else {
        return String::new();
    };
    let mut text = String::new();
    for block in content {
        let kind = block.get("type").and_then(Value::as_str);
        let chunk = match kind {
            Some("text") => block.get("text").and_then(Value::as_str),
            Some("thinking") => block.get("thinking").and_then(Value::as_str),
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
mod tests;
