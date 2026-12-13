//! The session's conversation as a tree, read from its file.
//!
//! A session file is not a flat transcript: every entry carries `parentId`, so
//! rewinding and re-prompting produces sibling branches in the same file. That
//! structure is the whole point of `navigate_tree` — the runtime can move the
//! conversation's leaf to any earlier entry — and a flat list throws it away.
//!
//! Read-only here: this module reports the shape so the UI can show it and name
//! an entry to branch at. Moving the leaf is the runtime's call.

pub(crate) mod records;

use std::collections::{HashMap, HashSet};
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

/// Keep the whole tree for navigation even though replay uses just one path.
pub fn read_tree(path: &Path) -> std::io::Result<BranchTree> {
    let file = std::fs::File::open(path)?;
    Ok(read_lines(BufReader::new(file).lines()))
}

fn read_lines(lines: impl Iterator<Item = std::io::Result<String>>) -> BranchTree {
    let records = records::read_records(lines, |entry, message| {
        let field = |value: &serde_json::Value, key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        (
            field(message, "role").unwrap_or_else(|| "user".into()),
            preview_of(message),
            field(entry, "timestamp"),
        )
    });
    let leaf = records.active.last().copied();
    let leaf_id = leaf.and_then(|index| records.entries[index].id.clone());
    let active: HashSet<_> = records.active.iter().copied().collect();
    let mut nodes = Vec::new();
    for (index, entry) in records.entries.iter().enumerate() {
        let (Some(id), Some((role, preview, timestamp))) = (&entry.id, &entry.message) else {
            continue;
        };
        nodes.push(BranchNode {
            id: id.clone(),
            role: role.clone(),
            parent_id: records.message_parent(entry),
            preview: preview.clone(),
            timestamp: timestamp.clone(),
            on_active_path: active.contains(&index),
            is_leaf: leaf == Some(index),
            depth: 0,
        });
    }

    nodes.sort_by(|left, right| {
        left.timestamp
            .cmp(&right.timestamp)
            .then_with(|| left.id.cmp(&right.id))
    });
    let (nodes, orphans) = order_nodes(nodes);
    BranchTree {
        nodes,
        leaf_id,
        orphans,
        malformed_lines: records.malformed_lines,
    }
}

/// Place parents before children, memoising their depth as we go. An orphan
/// is shown at the root and a cycle is shown once, without following it forever.
fn order_nodes(nodes: Vec<BranchNode>) -> (Vec<BranchNode>, usize) {
    let by_id: HashMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let mut ordered = Vec::with_capacity(nodes.len());
    let mut depths = vec![None; nodes.len()];
    let mut orphans = 0;
    for index in 0..nodes.len() {
        if depths[index].is_some() {
            continue;
        }
        let mut chain = Vec::new();
        let mut cursor = index;
        let mut depth = loop {
            if let Some(parent_depth) = depths[cursor] {
                break parent_depth + 1;
            }
            chain.push(cursor);
            depths[cursor] = Some(0);
            let Some(parent) = &nodes[cursor].parent_id else {
                break 0;
            };
            let Some(&parent_index) = by_id.get(parent.as_str()) else {
                orphans += 1;
                break 0;
            };
            cursor = parent_index;
        };
        for i in chain.into_iter().rev() {
            let mut node = nodes[i].clone();
            node.depth = depth;
            depths[i] = Some(depth);
            ordered.push(node);
            depth += 1;
        }
    }
    (ordered, orphans)
}

/// First line of the entry's visible text.
fn preview_of(message: &serde_json::Value) -> String {
    if message.get("role").and_then(serde_json::Value::as_str) == Some("user") {
        return cut(&crate::history::file_user_text(message), 72);
    }
    if let Some(text) = message.get("content").and_then(serde_json::Value::as_str) {
        return cut(text, 72);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, parent: Option<&str>, role: &str, text: &str) -> String {
        serde_json::json!({
            "type": "message", "id": id, "parentId": parent,
            "message": { "role": role, "content": text },
            "timestamp": format!("2026-01-01T00:00:0{id}.0Z"),
        })
        .to_string()
    }

    fn build_tree(entries: Vec<String>, leaf_id: Option<String>) -> BranchTree {
        let session = serde_json::json!({"type":"session", "leafId":leaf_id}).to_string();
        read_lines(std::iter::once(session).chain(entries).map(Ok))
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
