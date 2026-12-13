//! Read-only session index for OMP sessions.
//!
//! OMP has no "list sessions" RPC command (risk R1), so the only way to show a
//! session list is to read `~/.omp/agent/sessions/`. This module does exactly
//! that and nothing else — it never writes, never renames, never touches the
//! runtime's files.
//!
//! Design rules, from `implementation-notes.md` §7:
//!
//! - **Real layout, verified against OMP 19.4.6:** the tree is
//!   `<sessions>/<cwd-mangled>/<timestamp>_<uuid>.jsonl`. A file may start with a
//!   `title` record before the `session` header, so the header is the first line
//!   whose `type` is `session`, not necessarily line 1.
//! - A legacy layout (`<session>/session.jsonl`) is still accepted.
//! - Malformed lines are skipped and counted, never fatal: a half-written last
//!   line is normal while a session is live.
//! - Scanning is incremental: a file whose size and mtime are unchanged is not
//!   re-read, so a 500-session history does not become 500 reads per refresh.

mod reader;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use reader::read_session;
pub use reader::{SessionHeader, parse_header};

/// One session as the index knows it. Deliberately small: the list view needs
/// identity and ordering, not the transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: String,
    pub title: Option<String>,
    /// ISO-8601 timestamp as written by the runtime; kept verbatim.
    pub timestamp: String,
    pub cwd: String,
    /// Path to `session.jsonl`.
    pub path: PathBuf,
    /// Number of entries after the header, when known.
    pub entry_count: usize,
    /// First user message, used as a title when the runtime wrote none.
    ///
    /// RPC mode forces `PI_NO_TITLE=1` (verified in `main.ts`), so the runtime
    /// never generates a title for a session it hosts over RPC. Deriving one
    /// from the transcript avoids a model call and still gives the list
    /// something readable.
    pub first_user_text: Option<String>,
    /// Lines that failed to parse; surfaced so a corrupt session is visible.
    pub malformed_lines: usize,
}

/// What a scan learned, including how much it had to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexReport {
    pub sessions: Vec<SessionSummary>,
    /// Sessions parsed on this pass (as opposed to served from cache).
    pub re_read: usize,
    /// Sessions skipped because their file was unchanged.
    pub unchanged: usize,
    /// Directories that did not look like sessions.
    pub skipped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CacheEntry {
    size: u64,
    modified: Option<SystemTime>,
    summary: SessionSummary,
}

/// The index. Holds a cache; call `refresh` to scan.
#[derive(Debug, Default)]
pub struct SessionIndex {
    cache: std::collections::HashMap<PathBuf, CacheEntry>,
}

impl SessionIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Scan the default sessions root.
    ///
    /// The convenience every caller wants: the root comes from the environment
    /// and a missing one is an empty list rather than an error, because a fresh
    /// install has no sessions.
    pub fn refresh_default(&mut self) -> IndexReport {
        match default_sessions_root() {
            Some(root) => self.refresh(&root),
            None => IndexReport::default(),
        }
    }

    /// Scan `root` for sessions. Unreadable directories are reported as skipped,
    /// not as errors: an index that throws away the whole list because one
    /// directory is locked is worse than one that shows the rest.
    pub fn refresh(&mut self, root: &Path) -> IndexReport {
        let mut report = IndexReport::default();
        let Ok(entries) = fs::read_dir(root) else {
            return report;
        };

        let mut live: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();

        // Real layout: one directory per cwd, one `<timestamp>_<uuid>.jsonl`
        // per session inside it -- every one of them is a session, not only the
        // newest (audit 2026-12-09). A legacy `<dir>/session.jsonl` is just
        // another file in that list, and a top-level `.jsonl` is accepted too.
        let mut candidates: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let found = session_files(&path);
                if found.is_empty() {
                    report.skipped += 1;
                }
                candidates.extend(found);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
                candidates.push(path);
            } else {
                report.skipped += 1;
            }
        }

        for session_file in candidates {
            if !session_file.is_file() {
                report.skipped += 1;
                continue;
            }

            live.insert(session_file.clone());
            let metadata = match fs::metadata(&session_file) {
                Ok(metadata) => metadata,
                Err(_) => {
                    report.skipped += 1;
                    continue;
                }
            };
            let size = metadata.len();
            let modified = metadata.modified().ok();

            if let Some(cached) = self.cache.get(&session_file)
                && cached.size == size
                && cached.modified == modified
            {
                report.sessions.push(cached.summary.clone());
                report.unchanged += 1;
                continue;
            }

            match read_session(&session_file) {
                Some(summary) => {
                    self.cache.insert(
                        session_file.clone(),
                        CacheEntry {
                            size,
                            modified,
                            summary: summary.clone(),
                        },
                    );
                    report.sessions.push(summary);
                    report.re_read += 1;
                }
                None => {
                    // Not a session (or unreadable header): drop any stale cache
                    // entry so it cannot resurrect later.
                    self.cache.remove(&session_file);
                    report.skipped += 1;
                }
            }
        }

        // Drop cache entries for sessions that disappeared.
        self.cache.retain(|path, _| live.contains(path));

        // Newest first: the list view wants recent sessions at the top.
        report
            .sessions
            .sort_by(|left, right| right.timestamp.cmp(&left.timestamp));
        report
    }
}

/// Every session file inside one cwd directory, oldest first.
///
/// A directory holds one `.jsonl` per session that ran there; picking only the
/// newest hid every older conversation from the list and from search.
fn session_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("jsonl")
        })
        .collect();
    files.sort();
    files
}

/// The default session root: `~/.omp/agent/sessions`.
pub fn default_sessions_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(".omp")
            .join("agent")
            .join("sessions"),
    )
}

#[cfg(test)]
mod tests;
