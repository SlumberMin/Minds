//! The session's conversation as a tree, read from its file.
//!
//! A session file is not a flat transcript: every entry carries `parentId`, so
//! rewinding and re-prompting produces sibling branches in the same file. That
//! structure is the whole point of `navigate_tree` — the runtime can move the
//! conversation's leaf to any earlier entry — and a flat list throws it away.
//!
//! Read-only here: this module reports the shape so the UI can show it and name
//! an entry to branch at. Moving the leaf is the runtime's call.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// One conversation entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchNode {
    pub id: String,
    /// `user`, `assistant`, `system`, or `toolResult`.
    pub role: String,
    /// The entry this one follows; absent at the root.
    pub parent_id: Option<String>,
    /// First line of the entry's text, for the tree row.
    pub preview: String,
    /// ISO timestamp as the file wrote it.
    pub timestamp: Option<String>,
    /// True when the file's leaf is this entry or a descendant of it.
    pub on_active_path: bool,
    /// True when the runtime marked this as the session's current leaf.
    pub is_leaf: bool,
    /// Depth from the root, for indentation.
    pub depth: usize,
}

/// The whole tree, ordered so parents always precede their children.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchTree {
    pub nodes: Vec<BranchNode>,
    pub leaf_id: Option<String>,
    /// Entries whose parent is missing; they are shown at the root rather than
    /// dropped, so a partly-written file still renders.
    pub orphans: usize,
    /// Lines that failed to parse. A session being written by a live runtime
    /// ends mid-line; a large count means real damage.
    pub malformed_lines: usize,
}

/// Read the conversation tree from a session file.
///
/// Only `message` records are included: tool results and model changes are part
/// of the transcript but not branch points a person would navigate to.
pub fn read_tree(path: &Path) -> std::io::Result<BranchTree> {
    let file = std::fs::File::open(path)?;
    let mut raw: Vec<RawEntry> = Vec::new();
    let mut leaf_id = None;
    let mut malformed = 0usize;

    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            malformed += 1;
            continue;
        };
        match value.get("type").and_then(serde_json::Value::as_str) {
            Some("message") => {
                if let Some(entry) = raw_entry(&value) {
                    raw.push(entry);
                }
            }
            // The session header records which entry the leaf sits on.
            Some("session") => {
                leaf_id = value
                    .get("leafId")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string);
            }
            _ => {}
        }
    }
    let mut tree = build_tree(raw, leaf_id);
    tree.malformed_lines = malformed;
    Ok(tree)
}

pub(crate) struct RawEntry {
    id: String,
    role: String,
    parent_id: Option<String>,
    preview: String,
    timestamp: Option<String>,
}

fn raw_entry(value: &serde_json::Value) -> Option<RawEntry> {
    let message = value.get("message")?;
    let role = message
        .get("role")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("user")
        .to_string();
    Some(RawEntry {
        id: value
            .get("id")
            .and_then(serde_json::Value::as_str)?
            .to_string(),
        role,
        parent_id: value
            .get("parentId")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        preview: preview_of(message),
        timestamp: value
            .get("timestamp")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
    })
}

/// First line of the entry's visible text.
fn preview_of(message: &serde_json::Value) -> String {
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
                text.push(' ');
            }
            text.push_str(chunk);
            // Stop early on a character count, not bytes: a limit in bytes would
            // let a CJK message run eight times longer than an ASCII one.
            if text.chars().count() > 72 {
                break;
            }
        }
    }
    cut(&text, 72)
}

/// Trim to a display width on a character boundary.
fn cut(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    // `nth(max_chars)` counting from zero means a string of exactly `max_chars`
    // characters has no character at that index, so the test is `>=` on length.
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let at = trimmed
        .char_indices()
        .nth(max_chars)
        .map_or(trimmed.len(), |(index, _)| index);
    format!("{}…", &trimmed[..at])
}

/// Assemble the tree: compute depth, mark the active path, order parents first.
pub(crate) fn build_tree(raw: Vec<RawEntry>, leaf_id: Option<String>) -> BranchTree {
    let count = raw.len();
    let by_id: HashMap<&str, &RawEntry> =
        raw.iter().map(|entry| (entry.id.as_str(), entry)).collect();

    // Walk from the leaf to the root: those entries are on the active path.
    let mut active: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut cursor = leaf_id.as_deref();
    while let Some(id) = cursor {
        if !active.insert(id) {
            break; // A cycle would mean a corrupt file; stop rather than loop.
        }
        cursor = by_id.get(id).and_then(|entry| entry.parent_id.as_deref());
    }

    let mut orphans = 0usize;
    let mut nodes: Vec<BranchNode> = Vec::with_capacity(count);
    for entry in &raw {
        let mut depth = 0usize;
        let mut cursor = entry.parent_id.as_deref();
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        while let Some(parent) = cursor {
            // A missing parent means a partly-written file, not a root.
            if !seen.insert(parent) {
                break;
            }
            let Some(parent_entry) = by_id.get(parent) else {
                if depth == 0 {
                    orphans += 1;
                }
                break;
            };
            depth += 1;
            cursor = parent_entry.parent_id.as_deref();
        }
        nodes.push(BranchNode {
            id: entry.id.clone(),
            role: entry.role.clone(),
            parent_id: entry.parent_id.clone(),
            preview: entry.preview.clone(),
            timestamp: entry.timestamp.clone(),
            on_active_path: active.contains(entry.id.as_str()),
            is_leaf: leaf_id.as_deref() == Some(entry.id.as_str()),
            depth,
        });
    }

    // Parents before children, siblings by timestamp: a tree is only readable
    // if every row follows the one it hangs from.
    nodes.sort_by(|left, right| {
        left.timestamp
            .cmp(&right.timestamp)
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut ordered: Vec<BranchNode> = Vec::with_capacity(nodes.len());
    let mut placed: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Repeated sweeps: each pass places every node whose parent is already in.
    // Bounded by the node count, so a corrupt file cannot loop forever.
    while ordered.len() < nodes.len() {
        let mut progress = false;
        for node in &nodes {
            if placed.contains(&node.id) {
                continue;
            }
            let ready = match node.parent_id.as_deref() {
                None => true,
                Some(parent) => placed.contains(parent) || !by_id.contains_key(parent),
            };
            if ready {
                placed.insert(node.id.clone());
                ordered.push(node.clone());
                progress = true;
            }
        }
        if !progress {
            // Any remaining node references a parent outside the set of
            // messages (e.g. a tool result id); append them rather than lose
            // them.
            for node in &nodes {
                if !placed.contains(&node.id) {
                    placed.insert(node.id.clone());
                    ordered.push(node.clone());
                }
            }
        }
    }

    BranchTree {
        nodes: ordered,
        leaf_id,
        orphans,
        malformed_lines: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, parent: Option<&str>, role: &str, text: &str) -> RawEntry {
        RawEntry {
            id: id.to_string(),
            role: role.to_string(),
            parent_id: parent.map(str::to_string),
            preview: text.to_string(),
            timestamp: Some(format!("2026-01-01T00:00:0{id}.0Z")),
        }
    }

    /// A rewind-and-reprompt leaves two children under one parent; both must be
    /// visible, with only the leaf's ancestry marked active.
    #[test]
    fn keeps_both_sides_of_a_rewind() {
        let tree = build_tree(
            vec![
                entry("1", None, "user", "first"),
                entry("2", Some("1"), "assistant", "answer a"),
                entry("3", Some("1"), "assistant", "answer b"),
            ],
            Some("3".to_string()),
        );
        assert_eq!(tree.nodes.len(), 3);
        let active: Vec<&str> = tree
            .nodes
            .iter()
            .filter(|node| node.on_active_path)
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(active, vec!["1", "3"]);
        assert!(tree.nodes.iter().find(|n| n.id == "3").unwrap().is_leaf);
        assert!(!tree.nodes.iter().find(|n| n.id == "2").unwrap().is_leaf);
    }

    #[test]
    fn parents_are_ordered_before_children() {
        let tree = build_tree(
            vec![
                entry("child", Some("root"), "assistant", "two"),
                entry("root", None, "user", "one"),
            ],
            None,
        );
        assert_eq!(tree.nodes[0].id, "root");
        assert_eq!(tree.nodes[1].id, "child");
        assert_eq!(tree.nodes[1].depth, 1);
    }

    #[test]
    fn reports_a_missing_parent_without_dropping_the_entry() {
        let tree = build_tree(
            vec![entry("orphan", Some("gone"), "assistant", "text")],
            None,
        );
        assert_eq!(tree.nodes.len(), 1);
        assert_eq!(tree.orphans, 1);
        assert_eq!(tree.nodes[0].depth, 0);
    }

    /// A corrupt parent chain must not spin forever.
    #[test]
    fn survives_a_cycle_in_the_parent_chain() {
        let tree = build_tree(
            vec![
                entry("a", Some("b"), "user", "x"),
                entry("b", Some("a"), "assistant", "y"),
            ],
            Some("a".to_string()),
        );
        assert_eq!(tree.nodes.len(), 2);
    }

    /// The bound has to hold on characters, not bytes: 100 CJK characters are
    /// 300 bytes, and a byte limit would let a CJK preview run eight times longer
    /// than an ASCII one.
    #[test]
    fn cuts_a_long_preview_on_a_character_boundary() {
        let message = serde_json::json!({
            "role": "user",
            "content": [{ "type": "text", "text": "字".repeat(100) }]
        });
        let preview = preview_of(&message);
        assert!(preview.ends_with('…'), "{preview}");
        assert_eq!(preview.chars().count(), 73);
        // Cutting mid-codepoint would have panicked while slicing.
        assert!(
            preview
                .chars()
                .all(|character| character == '字' || character == '…')
        );
    }
}
