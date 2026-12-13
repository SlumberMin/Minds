//! SQLite storage for agent traces.
//!
//! Three tables:
//!
//! - `traces`: one row per recorded trace (a conversation turn or batch run).
//! - `spans`: one row per span, linked by `trace_id` and `parent_id`.
//! - `span_content`: large payloads (> 4 KB) offloaded from span rows.
//!
//! The schema is versioned with a simple `schema_version` table so future
//! migrations can detect and upgrade older databases.

use rusqlite::{Connection, params};

use crate::{Span, Trace, TraceStatus};
mod reliability;
mod spans;
pub use reliability::{ReliabilitySummary, ToolReliability, reliability_summary};
pub use spans::{insert_span, load_spans};

/// Errors from the storage layer.
#[derive(Debug)]
pub enum StorageError {
    Sqlite(rusqlite::Error),
    Serde(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => write!(formatter, "SQLite: {error}"),
            Self::Serde(reason) => write!(formatter, "序列化: {reason}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<rusqlite::Error> for StorageError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// The current schema version. Bumped when a migration is added.
const _SCHEMA_VERSION: i64 = 2;

/// Open (or create) the trace database at the given path and ensure the schema
/// is up to date.
pub fn open(path: &std::path::Path) -> Result<Connection, StorageError> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    migrate(&conn)?;
    Ok(conn)
}

/// Open an in-memory database (for tests).
pub fn open_in_memory() -> Result<Connection, StorageError> {
    let conn = Connection::open_in_memory()?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<(), StorageError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_version (
            version INTEGER NOT NULL
        );",
    )?;

    let current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_version",
        [],
        |row| row.get(0),
    )?;

    if current < 1 {
        conn.execute_batch(
            "CREATE TABLE traces (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                title TEXT,
                tags TEXT NOT NULL DEFAULT '[]',
                started_at INTEGER NOT NULL,
                finished_at INTEGER,
                status TEXT NOT NULL DEFAULT 'running'
            );

            CREATE TABLE spans (
                id TEXT PRIMARY KEY,
                trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
                parent_id TEXT,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'unset',
                started_at INTEGER NOT NULL,
                finished_at INTEGER,
                input TEXT,
                output TEXT,
                attributes TEXT NOT NULL DEFAULT '{}',
                events TEXT NOT NULL DEFAULT '[]',
                error_kind TEXT,
                error_message TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_spans_trace ON spans(trace_id);
            CREATE INDEX IF NOT EXISTS idx_traces_session ON traces(session_id);
            CREATE INDEX IF NOT EXISTS idx_traces_started ON traces(started_at DESC);

            CREATE TABLE span_content (
                key TEXT PRIMARY KEY,
                content BLOB NOT NULL,
                byte_size INTEGER NOT NULL
            );

            INSERT INTO schema_version (version) VALUES (1);",
        )?;
    }

    if current < 2 {
        // v2 (roadmap Phase 1): structured error category (A-J) and the
        // recovery action taken after the failure. Existing rows keep their
        // free-text kind/message; category degrades to Unknown on read.
        // Per-column checks keep a crash mid-migration recoverable: re-running
        // skips columns that already exist instead of failing on duplicates.
        let mut stmt = conn.prepare("PRAGMA table_info(spans)")?;
        let existing: std::collections::HashSet<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);
        let mut ddl = String::new();
        if !existing.contains("error_category") {
            ddl.push_str("ALTER TABLE spans ADD COLUMN error_category TEXT; ");
        }
        if !existing.contains("recovery_action") {
            ddl.push_str("ALTER TABLE spans ADD COLUMN recovery_action TEXT; ");
        }
        ddl.push_str(
            "CREATE INDEX IF NOT EXISTS idx_spans_error_category ON spans(error_category); ",
        );
        ddl.push_str("INSERT INTO schema_version (version) VALUES (2);");
        conn.execute_batch(&ddl)?;
    }

    Ok(())
}

/// Insert a trace record.
pub fn insert_trace(conn: &Connection, trace: &Trace) -> Result<(), StorageError> {
    let tags =
        serde_json::to_string(&trace.tags).map_err(|e| StorageError::Serde(e.to_string()))?;
    let status = status_to_str(trace.status);
    conn.execute(
        "INSERT INTO traces (id, session_id, title, tags, started_at, finished_at, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            trace.id,
            trace.session_id,
            trace.title,
            tags,
            trace.started_at,
            trace.finished_at,
            status,
        ],
    )?;
    Ok(())
}

/// Mark a trace as finished with the given status.
pub fn finish_trace(
    conn: &Connection,
    trace_id: &str,
    status: TraceStatus,
    finished_at: i64,
) -> Result<(), StorageError> {
    let s = status_to_str(status);
    conn.execute(
        "UPDATE traces SET status = ?1, finished_at = ?2 WHERE id = ?3",
        params![s, finished_at, trace_id],
    )?;
    Ok(())
}

/// A completed turn is one transaction, including offloaded payloads.
pub fn insert_completed(
    conn: &mut Connection,
    trace: &Trace,
    spans: &[Span],
) -> Result<(), StorageError> {
    let txn = conn.transaction()?;
    insert_trace(&txn, trace)?;
    for span in spans {
        if span.trace_id != trace.id {
            return Err(StorageError::Serde(
                "span does not belong to this trace".into(),
            ));
        }
        insert_span(&txn, span)?;
    }
    txn.commit()?;
    Ok(())
}

/// Load a trace by ID.
pub fn load_trace(conn: &Connection, trace_id: &str) -> Result<Option<Trace>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, session_id, title, tags, started_at, finished_at, status FROM traces WHERE id = ?1",
    )?;
    let result = stmt.query_row(params![trace_id], |row| {
        let tags_str: String = row.get(3)?;
        let status_str: String = row.get(6)?;
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            tags_str,
            row.get::<_, i64>(4)?,
            row.get::<_, Option<i64>>(5)?,
            status_str,
        ))
    });

    match result {
        Ok((id, session_id, title, tags_str, started_at, finished_at, status_str)) => {
            let tags: Vec<String> =
                serde_json::from_str(&tags_str).map_err(|e| StorageError::Serde(e.to_string()))?;
            let status = parse_trace_status(&status_str);
            Ok(Some(Trace {
                id,
                session_id,
                title,
                tags,
                started_at,
                finished_at,
                status,
            }))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(StorageError::Sqlite(error)),
    }
}

/// List traces for a session, newest first.
pub fn list_traces(
    conn: &Connection,
    session_id: Option<&str>,
    limit: i64,
) -> Result<Vec<Trace>, StorageError> {
    let (sql, params_vec): (&str, Vec<Box<dyn rusqlite::types::ToSql>>) = match session_id {
        Some(sid) => (
            "SELECT id, session_id, title, tags, started_at, finished_at, status
             FROM traces WHERE session_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT ?2",
            vec![Box::new(sid.to_string()) as _, Box::new(limit) as _],
        ),
        None => (
            "SELECT id, session_id, title, tags, started_at, finished_at, status
             FROM traces ORDER BY started_at DESC, rowid DESC LIMIT ?1",
            vec![Box::new(limit) as _],
        ),
    };

    let mut stmt = conn.prepare(sql)?;
    let params_ref: Vec<&dyn rusqlite::types::ToSql> =
        params_vec.iter().map(|p| p.as_ref()).collect();
    let rows = stmt.query_map(params_ref.as_slice(), |row| {
        let tags_str: String = row.get(3)?;
        let status_str: String = row.get(6)?;
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            tags_str,
            row.get::<_, i64>(4)?,
            row.get::<_, Option<i64>>(5)?,
            status_str,
        ))
    })?;

    let mut traces = Vec::new();
    for row in rows {
        let (id, session_id, title, tags_str, started_at, finished_at, status_str) = row?;
        let tags: Vec<String> =
            serde_json::from_str(&tags_str).map_err(|e| StorageError::Serde(e.to_string()))?;
        let status = parse_trace_status(&status_str);
        traces.push(Trace {
            id,
            session_id,
            title,
            tags,
            started_at,
            finished_at,
            status,
        });
    }
    Ok(traces)
}

/// Count the spans for a trace.
pub fn count_spans(conn: &Connection, trace_id: &str) -> Result<i64, StorageError> {
    conn.query_row(
        "SELECT COUNT(*) FROM spans WHERE trace_id = ?1",
        params![trace_id],
        |row| row.get(0),
    )
    .map_err(StorageError::from)
}

fn status_to_str(status: TraceStatus) -> &'static str {
    match status {
        TraceStatus::Running => "running",
        TraceStatus::Completed => "completed",
        TraceStatus::Failed => "failed",
        TraceStatus::Cancelled => "cancelled",
    }
}

fn parse_trace_status(s: &str) -> TraceStatus {
    match s {
        "completed" => TraceStatus::Completed,
        "failed" => TraceStatus::Failed,
        "cancelled" => TraceStatus::Cancelled,
        _ => TraceStatus::Running,
    }
}

#[cfg(test)]
mod tests;
