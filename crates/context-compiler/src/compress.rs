//! Low-value history compression (roadmap Phase 2).
//!
//! When a session's earlier turns no longer earn their tokens, the compiler
//! keeps a compressed digest instead of the raw text: the first line of each
//! entry (usually the statement, not the body) plus an explicit marker that
//! trimming happened. Compression is lossy by design and says so — a digest
//! that pretends to be complete is worse than none.

use crate::{estimate_tokens, tokens, units};

/// One compressible history entry: a turn, a tool result, a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Short stable label, e.g. `turn-12` or `tool:bash`.
    pub id: String,
    /// Full text.
    pub text: String,
    /// Whether this entry is still pulling its weight. Pinned entries (the
    /// current task statement, decisions) are never compressed away piece by
    /// piece — they are either kept whole or dropped whole by the caller.
    pub pinned: bool,
}

impl HistoryEntry {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            pinned: false,
        }
    }

    pub fn pinned(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            pinned: true,
        }
    }

    pub fn tokens(&self) -> usize {
        estimate_tokens(&self.text)
    }
}

/// Result of one compression pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionReport {
    /// Entries after compression, in the original order.
    pub entries: Vec<String>,
    /// Estimated tokens before and after joining entries with a single LF.
    /// Pinned entries and minimum stubs can exceed the requested budget.
    pub tokens_before: usize,
    pub tokens_after: usize,
    /// Number of distinct entries reduced to a digest or a stub.
    pub compressed: usize,
}

/// Compress `entries` until the total fits `budget`, or no more compression
/// is possible without dropping pinned content.
///
/// Strategy, in order:
/// 1. Unpinned entries longer than one line collapse to their first line
///    (capped), oldest first — old turns lose detail before recent ones.
/// 2. If still over budget, unpinned entries collapse to a one-line stub
///    carrying only their id.
/// 3. Pinned entries are never touched.
pub fn compress_to_budget(entries: &[HistoryEntry], budget: usize) -> CompressionReport {
    let mut texts: Vec<_> = entries.iter().map(|entry| entry.text.clone()).collect();
    let mut sizes: Vec<_> = texts.iter().map(|text| units(text)).collect();
    let mut total = sizes.iter().sum::<usize>() + entries.len().saturating_sub(1) * units("\n");
    let tokens_before = tokens(total);
    for digest_pass in [true, false] {
        for (i, entry) in entries.iter().enumerate() {
            if tokens(total) <= budget {
                break;
            }
            if entry.pinned {
                continue;
            }
            let candidate = if digest_pass {
                let Some(digest) = first_line_digest(&entry.text) else {
                    continue;
                };
                digest
            } else {
                format!("[{} 已压缩]", entry.id)
            };
            let size = units(&candidate);
            if size < sizes[i] {
                total -= sizes[i] - size;
                sizes[i] = size;
                texts[i] = candidate;
            }
        }
    }

    let compressed = entries
        .iter()
        .zip(&texts)
        .filter(|(entry, text)| entry.text.as_str() != text.as_str())
        .count();
    CompressionReport {
        entries: texts,
        tokens_before,
        tokens_after: tokens(total),
        compressed,
    }
}

/// Only shorten a long line at an unambiguous boundary. Complex sequences
/// (combining marks, joined emoji, flags) stay intact. If there is no such
/// boundary the second pass can use the labelled stub instead.
fn first_line_digest(text: &str) -> Option<String> {
    const CAP_CHARS: usize = 160;
    let first = text.lines().next()?.trim_end();
    if first.is_empty() {
        return None;
    }
    let simple = |c: char| c.is_ascii() || ('\u{4e00}'..='\u{9fff}').contains(&c);
    let mut previous_simple = false;
    let mut boundary = None;
    for (index, (offset, ch)) in first.char_indices().enumerate() {
        let current_simple = simple(ch);
        if previous_simple && current_simple {
            boundary = Some(offset);
        }
        if index == CAP_CHARS {
            return boundary.map(|end| format!("{}…", &first[..end]));
        }
        previous_simple = current_simple;
    }
    Some(first.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, lines: usize) -> HistoryEntry {
        let body = (0..lines)
            .map(|i| format!("line {i} of {id} with some detail to trim"))
            .collect::<Vec<_>>()
            .join("\n");
        HistoryEntry::new(id, body)
    }

    #[test]
    fn fits_without_compression_when_small() {
        let entries = vec![entry("a", 1), entry("b", 1)];
        let report = compress_to_budget(&entries, 10_000);
        assert_eq!(report.compressed, 0);
        assert_eq!(report.tokens_before, report.tokens_after);
    }

    #[test]
    fn compresses_oldest_first_and_reports() {
        let entries = vec![entry("old", 12), entry("new", 12)];
        let report = compress_to_budget(&entries, 80);
        assert!(report.tokens_after <= 80, "after {}", report.tokens_after);
        assert!(report.compressed >= 1);
        // The newest entry keeps more of itself than the oldest.
        assert!(
            report.entries[1].lines().count() >= report.entries[0].lines().count(),
            "newest={} oldest={}",
            report.entries[1].lines().count(),
            report.entries[0].lines().count()
        );
    }

    #[test]
    fn pinned_entries_are_never_compressed() {
        let big = "x".repeat(400);
        let entries = vec![HistoryEntry::pinned("goal", big.clone()), entry("noise", 8)];
        let report = compress_to_budget(&entries, 10);
        assert_eq!(report.entries[0], big);
    }

    #[test]
    fn digest_keeps_first_line_and_marks_truncation() {
        let long = format!("{}\nsecond line", "y".repeat(200));
        let digest = first_line_digest(&long).expect("safe cut");
        assert!(digest.ends_with('…'));
        assert!(digest.chars().count() <= 161);
    }

    #[test]
    fn joined_cost_includes_separators_and_rounds_once() {
        for texts in [
            vec![],
            vec!["abcd", "中文"],
            vec!["a", "b", "c"],
            vec!["🙂", "ä", "🧑‍💻"],
        ] {
            let entries = texts
                .iter()
                .map(|t| HistoryEntry::pinned("goal", *t))
                .collect::<Vec<_>>();
            let report = compress_to_budget(&entries, 0);
            assert_eq!(report.tokens_before, estimate_tokens(&texts.join("\n")));
            assert_eq!(report.tokens_after, report.tokens_before);
            assert_eq!(report.entries, texts);
            assert_eq!(report.compressed, 0);
        }
    }

    #[test]
    fn exact_boundary_preserves_recent_entry_and_counts_each_change_once() {
        let entries = [
            HistoryEntry::new("first", "旧\n补充信息"),
            HistoryEntry::new("second", "新\nabcd"),
        ];
        let budget = estimate_tokens("旧\n新\nabcd");
        let report = compress_to_budget(&entries, budget);
        assert_eq!(report.entries, ["旧", "新\nabcd"]);
        assert_eq!(report.tokens_after, budget);
        assert_eq!(report.compressed, 1);
        let report = compress_to_budget(&[HistoryEntry::new("x", "汉".repeat(300))], 8);
        assert_eq!(report.compressed, 1);
        assert_eq!(report.entries, ["[x 已压缩]"]);
        assert_eq!(report.tokens_after, estimate_tokens(&report.entries[0]));
    }

    #[test]
    fn digest_never_splits_a_multibyte_or_joined_symbol() {
        let han = first_line_digest(&"中".repeat(161)).unwrap();
        assert_eq!(han, format!("{}…", "中".repeat(160)));
        for cluster in ["e\u{301}", "👩‍💻", "🇨🇳", "👍🏽"] {
            let text = format!("{}{cluster}rest", "x".repeat(159));
            let digest = first_line_digest(&text).unwrap();
            assert!(digest.trim_end_matches('…').chars().all(|c| c == 'x'));
        }
        assert!(first_line_digest(&"👩‍💻".repeat(100)).is_none());
    }
}
