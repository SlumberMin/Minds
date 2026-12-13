//! Parse one JSONL file without retaining the transcript in the index.
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

use minds_runtime::prompt::original;
use serde::Deserialize;
use serde_json::Value;

use super::SessionSummary;
use crate::history::file_user_text;

/// The header line of `session.jsonl`. Only the fields the index uses.
#[derive(Debug, Deserialize)]
struct SessionHeaderWire {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    title: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
}

/// Parse a header line. Returns `None` for anything that is not a session
/// header, so a corrupt or foreign file is skipped rather than reported as a
/// session with empty fields.
pub fn parse_header(line: &str) -> Option<SessionHeader> {
    let wire: SessionHeaderWire = serde_json::from_str(line).ok()?;
    if wire.kind.as_deref() != Some("session") {
        return None;
    }
    Some(SessionHeader {
        id: wire.id?,
        title: wire.title.map(|title| original(&title).to_owned()),
        timestamp: wire.timestamp?,
        // Older exports may lack a working directory. Keep them separate
        // from every workspace instead of attributing them to the current one.
        cwd: wire.cwd.unwrap_or_default(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHeader {
    pub id: String,
    pub title: Option<String>,
    pub timestamp: String,
    pub cwd: String,
}

/// Scan the first eight lines for a header (some files start with a title
/// slot). Count message records and keep only the first nonempty user text.
pub(super) fn read_session(path: &Path) -> Option<SessionSummary> {
    let file = fs::File::open(path).ok()?;
    let mut lines = BufReader::new(file).lines();
    let header = lines
        .by_ref()
        .take(8)
        .map_while(Result::ok)
        .find_map(|line| parse_header(&line))?;

    let mut summary = SessionSummary {
        id: header.id,
        title: header.title,
        timestamp: header.timestamp,
        cwd: header.cwd,
        path: path.to_path_buf(),
        entry_count: 0,
        first_user_text: None,
        malformed_lines: 0,
    };
    for line in lines {
        let Ok(line) = line else {
            summary.malformed_lines += 1;
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            summary.malformed_lines += 1;
            continue;
        };
        if value.get("type").and_then(Value::as_str) != Some("message") {
            continue;
        }
        summary.entry_count += 1;
        if summary.first_user_text.is_none() {
            summary.first_user_text = user_preview(value.get("message").unwrap_or(&value));
        }
    }
    Some(summary)
}

/// Restore before clipping: the integrity check needs the entire text.
fn user_preview(message: &Value) -> Option<String> {
    if message.get("role")?.as_str()? != "user" {
        return None;
    }
    let text = file_user_text(message);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.chars().take(80).collect())
}
