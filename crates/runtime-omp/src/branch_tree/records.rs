//! One pass over the journal for both the tree and the offline transcript.
//! Keep parent links for *all* entries, but only the projected message bodies.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

pub(crate) struct Record<T> {
    pub(super) id: Option<String>,
    pub(super) parent_id: Option<String>,
    pub(crate) message: Option<T>,
}

pub(crate) struct Records<T> {
    pub(super) entries: Vec<Record<T>>,
    by_id: HashMap<String, usize>,
    /// Message indices in root-to-leaf order, skipping run-state entries.
    pub(super) active: Vec<usize>,
    pub(crate) malformed_lines: usize,
}

impl<T> Records<T> {
    pub(crate) fn into_active(mut self) -> impl Iterator<Item = T> {
        self.active
            .into_iter()
            .filter_map(move |index| self.entries[index].message.take())
    }

    /// Collapse runs of non-message entries for the visible tree. Preserve an
    /// unknown parent so the tree can still flag an orphan.
    pub(super) fn message_parent(&self, record: &Record<T>) -> Option<String> {
        let mut parent = record.parent_id.as_ref()?;
        let mut seen = HashSet::new();
        while let Some(&index) = self.by_id.get(parent) {
            let entry = &self.entries[index];
            if entry.message.is_some() || !seen.insert(index) {
                break;
            }
            parent = entry.parent_id.as_ref()?;
        }
        Some(parent.clone())
    }
}

fn id_of(value: &Value) -> Option<&str> {
    value.as_str().filter(|id| !id.is_empty())
}

/// `project` runs before reading the next line, so a file full of image
/// payloads never needs to be retained in memory just to resolve a branch.
pub(crate) fn read_records<T>(
    lines: impl Iterator<Item = std::io::Result<String>>,
    mut project: impl FnMut(&Value, &Value) -> T,
) -> Records<T> {
    let mut entries = Vec::new();
    let mut by_id = HashMap::new();
    let mut malformed_lines = 0;
    let mut header_leaf = None;
    let mut last_leaf = None;
    let mut fallback = None;
    let mut linked = false;
    let mut has_message_ids = false;

    for line in lines {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            malformed_lines += 1;
            continue;
        };
        let Some(kind) = value.get("type").and_then(Value::as_str) else {
            continue;
        };
        if kind == "session" {
            header_leaf = value.get("leafId").and_then(id_of).map(str::to_owned);
            continue;
        }
        let id = value.get("id").and_then(id_of);
        let message = value
            .get("message")
            .filter(|body| kind == "message" && body.is_object());
        let has_link = value.get("parentId").is_some() || value.get("activeLeafId").is_some();
        if message.is_none() && (id.is_none() || !has_link) {
            continue;
        }
        let index = if let Some(id) = id {
            linked |= has_link;
            has_message_ids |= message.is_some();
            // An off-branch write (e.g. late usage) can explicitly keep or
            // clear the previous leaf. A dangling pointer after a rollback
            // falls back to the last entry that selected itself.
            last_leaf = match value.get("activeLeafId") {
                Some(Value::Null) => None,
                Some(target) => id_of(target).map(str::to_owned),
                None => Some(id.to_owned()),
            };
            if last_leaf.as_deref() == Some(id) {
                fallback = Some(id.to_owned());
            }
            *by_id.entry(id.to_owned()).or_insert(entries.len())
        } else {
            entries.len()
        };
        let record = Record {
            id: id.map(str::to_owned),
            parent_id: value.get("parentId").and_then(id_of).map(str::to_owned),
            message: message.map(|body| project(&value, body)),
        };
        if index == entries.len() {
            entries.push(record);
        } else {
            // Repeated ids describe one node, never two events or two charges.
            entries[index] = record;
        }
    }

    let leaf = header_leaf
        .as_ref()
        .and_then(|id| by_id.get(id))
        .or_else(|| {
            by_id
                .get(last_leaf.as_ref()?)
                .or_else(|| by_id.get(fallback.as_ref()?))
        })
        .copied();
    let mut active = Vec::new();
    if linked && has_message_ids {
        let mut seen = HashSet::new();
        let mut cursor = leaf;
        while let Some(index) = cursor {
            if !seen.insert(index) {
                break;
            }
            let record = &entries[index];
            if record.message.is_some() {
                active.push(index);
            }
            cursor = record
                .parent_id
                .as_ref()
                .and_then(|id| by_id.get(id))
                .copied();
        }
        active.reverse();
    } else {
        // Older flat logs may have neither ids nor parent links.
        active.extend((0..entries.len()).filter(|&i| entries[i].message.is_some()));
    }
    Records {
        entries,
        by_id,
        active,
        malformed_lines,
    }
}
