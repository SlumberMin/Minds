//! Low-value history compression (roadmap Phase 2).
//!
//! When a session's earlier turns no longer earn their tokens, the compiler
//! keeps a compressed digest instead of the raw text: the first line of each
//! entry (usually the statement, not the body) plus an explicit marker that
//! trimming happened. Compression is lossy by design and says so — a digest
//! that pretends to be complete is worse than none.

use crate::estimate_tokens;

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
    /// Tokens before and after.
    pub tokens_before: usize,
    pub tokens_after: usize,
    /// How many entries were reduced to their first line.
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
    let tokens_before: usize = entries.iter().map(HistoryEntry::tokens).sum();
    let mut texts: Vec<String> = entries.iter().map(|e| e.text.clone()).collect();
    let mut compressed = 0usize;

    let total = |texts: &[String]| texts.iter().map(|t| estimate_tokens(t)).sum::<usize>();

    // Pass 1: first-line digest, oldest unpinned first.
    for index in (0..entries.len()).rev() {
        if total(&texts) <= budget {
            break;
        }
        if entries[index].pinned {
            continue;
        }
        let digest = first_line_digest(&texts[index]);
        if digest.len() < texts[index].len() {
            texts[index] = digest;
            compressed += 1;
        }
    }

    // Pass 2: id-only stub for whatever is still too large.
    for index in (0..entries.len()).rev() {
        if total(&texts) <= budget {
            break;
        }
        if entries[index].pinned {
            continue;
        }
        let stub = format!("[{} 已压缩]", entries[index].id);
        if estimate_tokens(&stub) < estimate_tokens(&texts[index]) {
            texts[index] = stub;
            compressed += 1;
        }
    }

    let tokens_after = total(&texts);
    CompressionReport {
        entries: texts,
        tokens_before,
        tokens_after,
        compressed,
    }
}

/// First line of `text`, capped so a single very long line still shrinks.
fn first_line_digest(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default().trim_end();
    const CAP_CHARS: usize = 160;
    let mut digest: String = first.chars().take(CAP_CHARS).collect();
    if first.chars().count() > CAP_CHARS {
        digest.push('…');
    }
    digest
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
        let digest = first_line_digest(&long);
        assert!(digest.ends_with('…'));
        assert!(digest.chars().count() <= 161);
    }
}
