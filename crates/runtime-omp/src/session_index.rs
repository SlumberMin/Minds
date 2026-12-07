//! Read-only session index for OMP sessions.
//!
//! OMP has no "list sessions" RPC command (risk R1), so the only way to show a
//! session list is to read `~/.omp/agent/sessions/`. This module does exactly
//! that and nothing else — it never writes, never renames, never touches the
//! runtime's files.
//!
//! Design rules, from `implementation-notes.md` §7:
//!
//! - A session is a directory containing `session.jsonl`; the first line is the
//!   header (id, timestamp, cwd, optional title), later lines are entries.
//! - Malformed lines are skipped and counted, never fatal: a half-written last
//!   line is normal while a session is live.
//! - Scanning is incremental: a file whose size and mtime are unchanged is not
//!   re-read, so a 500-session history does not become 500 reads per refresh.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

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
        title: wire.title,
        timestamp: wire.timestamp?,
        cwd: wire.cwd?,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHeader {
    pub id: String,
    pub title: Option<String>,
    pub timestamp: String,
    pub cwd: String,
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

    /// Scan `root` for sessions. Unreadable directories are reported as skipped,
    /// not as errors: an index that throws away the whole list because one
    /// directory is locked is worse than one that shows the rest.
    pub fn refresh(&mut self, root: &Path) -> IndexReport {
        let mut report = IndexReport::default();
        let Ok(entries) = fs::read_dir(root) else {
            return report;
        };

        let mut live: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();

        for entry in entries.flatten() {
            let session_file = if entry.path().is_dir() {
                entry.path().join("session.jsonl")
            } else {
                // Old layouts may keep `session.jsonl` directly under the root.
                entry.path()
            };
            if session_file.file_name().and_then(|name| name.to_str()) != Some("session.jsonl")
                || !session_file.is_file()
            {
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
                Some((summary, malformed)) => {
                    let mut summary = summary;
                    summary.malformed_lines = malformed;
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

/// Read one session file. Returns the summary and the malformed-line count, or
/// `None` when the header is missing or unparseable.
fn read_session(path: &Path) -> Option<(SessionSummary, usize)> {
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let header_line = loop {
        match lines.next() {
            Some(Ok(line)) if !line.trim().is_empty() => break line,
            Some(Ok(_)) => continue,
            _ => return None,
        }
    };
    let header = parse_header(&header_line)?;

    let mut entry_count = 0usize;
    let mut malformed = 0usize;
    for line in lines {
        match line {
            Ok(line) => {
                if line.trim().is_empty() {
                    continue;
                }
                if serde_json::from_str::<serde_json::Value>(&line).is_ok() {
                    entry_count += 1;
                } else {
                    malformed += 1;
                }
            }
            // An unreadable tail (a live session still being written) is not a
            // corrupt session: count it and keep what we have.
            Err(_) => {
                malformed += 1;
                break;
            }
        }
    }

    Some((
        SessionSummary {
            id: header.id,
            title: header.title,
            timestamp: header.timestamp,
            cwd: header.cwd,
            path: path.to_path_buf(),
            entry_count,
            malformed_lines: 0,
        },
        malformed,
    ))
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
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("minds-session-index-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp root");
        dir
    }

    fn write_session(root: &Path, dir: &str, header: &str, entries: &[&str]) {
        let session_dir = root.join(dir);
        fs::create_dir_all(&session_dir).expect("create session dir");
        let mut file = fs::File::create(session_dir.join("session.jsonl")).expect("create file");
        writeln!(file, "{header}").expect("write header");
        for entry in entries {
            writeln!(file, "{entry}").expect("write entry");
        }
    }

    const HEADER: &str = r#"{"type":"session","id":"sess-1","timestamp":"2026-12-07T10:00:00Z","cwd":"/repo","title":"First"}"#;

    #[test]
    fn finds_sessions_and_orders_them_newest_first() {
        let root = temp_root("order");
        write_session(
            &root,
            "a",
            r#"{"type":"session","id":"old","timestamp":"2026-12-01T00:00:00Z","cwd":"/a"}"#,
            &[],
        );
        write_session(
            &root,
            "b",
            r#"{"type":"session","id":"new","timestamp":"2026-12-07T00:00:00Z","cwd":"/b"}"#,
            &[],
        );

        let mut index = SessionIndex::new();
        let report = index.refresh(&root);
        assert_eq!(report.sessions.len(), 2);
        assert_eq!(report.sessions[0].id, "new");
        assert_eq!(report.sessions[1].id, "old");
    }

    #[test]
    fn reads_title_cwd_and_counts_entries() {
        let root = temp_root("fields");
        write_session(
            &root,
            "a",
            HEADER,
            &[
                r#"{"type":"message","role":"user"}"#,
                r#"{"type":"message"}"#,
            ],
        );

        let mut index = SessionIndex::new();
        let report = index.refresh(&root);
        let session = &report.sessions[0];
        assert_eq!(session.title.as_deref(), Some("First"));
        assert_eq!(session.cwd, "/repo");
        assert_eq!(session.entry_count, 2);
        assert_eq!(session.malformed_lines, 0);
    }

    #[test]
    fn a_malformed_line_is_counted_not_fatal() {
        let root = temp_root("malformed");
        write_session(&root, "a", HEADER, &[r#"{"ok":true}"#, "not json at all"]);

        let mut index = SessionIndex::new();
        let report = index.refresh(&root);
        assert_eq!(report.sessions.len(), 1);
        assert_eq!(report.sessions[0].malformed_lines, 1);
        assert_eq!(report.sessions[0].entry_count, 1);
    }

    #[test]
    fn a_file_without_a_session_header_is_skipped() {
        let root = temp_root("noheader");
        write_session(&root, "a", r#"{"type":"not-a-session"}"#, &[]);

        let mut index = SessionIndex::new();
        let report = index.refresh(&root);
        assert!(report.sessions.is_empty());
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn an_empty_file_is_skipped_without_panicking() {
        let root = temp_root("empty");
        let dir = root.join("a");
        fs::create_dir_all(&dir).unwrap();
        fs::File::create(dir.join("session.jsonl")).unwrap();

        let mut index = SessionIndex::new();
        let report = index.refresh(&root);
        assert!(report.sessions.is_empty());
    }

    #[test]
    fn an_unchanged_file_is_not_re_read() {
        let root = temp_root("cache");
        write_session(&root, "a", HEADER, &[r#"{"ok":true}"#]);

        let mut index = SessionIndex::new();
        let first = index.refresh(&root);
        assert_eq!(first.re_read, 1);
        assert_eq!(first.unchanged, 0);

        let second = index.refresh(&root);
        assert_eq!(second.re_read, 0);
        assert_eq!(second.unchanged, 1);
        assert_eq!(second.sessions.len(), 1);
    }

    #[test]
    fn a_changed_file_is_re_read() {
        let root = temp_root("changed");
        write_session(&root, "a", HEADER, &[]);

        let mut index = SessionIndex::new();
        let _ = index.refresh(&root);

        // Append an entry; the size changes so the cache must miss.
        let path = root.join("a").join("session.jsonl");
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, r#"{{"ok":true}}"#).unwrap();

        let report = index.refresh(&root);
        assert_eq!(report.re_read, 1);
        assert_eq!(report.sessions[0].entry_count, 1);
    }

    #[test]
    fn a_removed_session_leaves_the_index() {
        let root = temp_root("removed");
        write_session(&root, "a", HEADER, &[]);
        let mut index = SessionIndex::new();
        assert_eq!(index.refresh(&root).sessions.len(), 1);

        fs::remove_dir_all(root.join("a")).unwrap();
        assert_eq!(index.refresh(&root).sessions.len(), 0);
    }

    #[test]
    fn a_missing_root_is_an_empty_index_not_an_error() {
        let mut index = SessionIndex::new();
        let report = index.refresh(Path::new("Z:/definitely/missing/sessions"));
        assert!(report.sessions.is_empty());
    }

    #[test]
    fn unrelated_files_are_counted_as_skipped() {
        let root = temp_root("unrelated");
        fs::write(root.join("notes.txt"), b"hi").unwrap();
        let mut index = SessionIndex::new();
        let report = index.refresh(&root);
        assert!(report.sessions.is_empty());
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn a_header_missing_required_fields_is_rejected() {
        assert!(parse_header(r#"{"type":"session","id":"x"}"#).is_none());
        assert!(parse_header(HEADER).is_some());
    }
}
