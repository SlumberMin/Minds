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

use crate::{
    ContentSource, ErrorCategory, RecoveryAction, Span, SpanContent, SpanError, SpanEvent,
    SpanKind, SpanStatus, Trace, TraceStatus, sanitize::sanitize_value,
};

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

/// Insert a span record. Large input/output payloads are offloaded to
/// `span_content` automatically.
pub fn insert_span(conn: &Connection, span: &Span) -> Result<(), StorageError> {
    let kind_tag = span.kind.tag();
    let attributes =
        serde_json::to_string(&span.kind).map_err(|e| StorageError::Serde(e.to_string()))?;
    let events =
        serde_json::to_string(&span.events).map_err(|e| StorageError::Serde(e.to_string()))?;
    let status = span_status_to_str(span.status);

    let input_key = match &span.input {
        Some(content) if content.source == ContentSource::Ref => {
            Some(store_content(conn, &content.value)?)
        }
        _ => None,
    };
    let input_stored = match &span.input {
        Some(content) if content.source == ContentSource::Inline => Some(
            serde_json::to_string(&content.value)
                .map_err(|e| StorageError::Serde(e.to_string()))?,
        ),
        Some(content) if content.source == ContentSource::Ref => input_key,
        _ => None,
    };

    let output_key = match &span.output {
        Some(content) if content.source == ContentSource::Ref => {
            Some(store_content(conn, &content.value)?)
        }
        _ => None,
    };
    let output_stored = match &span.output {
        Some(content) if content.source == ContentSource::Inline => Some(
            serde_json::to_string(&content.value)
                .map_err(|e| StorageError::Serde(e.to_string()))?,
        ),
        Some(content) if content.source == ContentSource::Ref => output_key,
        _ => None,
    };

    let (error_kind, error_message, error_category, recovery_action) = span
        .error
        .as_ref()
        .map(|e| {
            (
                Some(e.kind.as_str()),
                Some(e.message.as_str()),
                Some(e.category.code()),
                Some(e.recovery_action.as_str()),
            )
        })
        .unwrap_or((None, None, None, None));

    conn.execute(
        "INSERT INTO spans (id, trace_id, parent_id, kind, name, status, started_at, finished_at,
         input, output, attributes, events, error_kind, error_message, error_category,
         recovery_action)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            span.id,
            span.trace_id,
            span.parent_id,
            kind_tag,
            span.name,
            status,
            span.started_at,
            span.finished_at,
            input_stored,
            output_stored,
            attributes,
            events,
            error_kind,
            error_message,
            error_category,
            recovery_action,
        ],
    )?;
    Ok(())
}

/// Resolve a stored ref key back to its JSON value, if present.
fn load_ref_from(conn: &Connection, key: &str) -> Option<serde_json::Value> {
    let bytes: Vec<u8> = conn
        .query_row(
            "SELECT content FROM span_content WHERE key = ?1",
            rusqlite::params![key],
            |row| row.get(0),
        )
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn store_content(conn: &Connection, value: &serde_json::Value) -> Result<String, StorageError> {
    let bytes = serde_json::to_vec(value).map_err(|e| StorageError::Serde(e.to_string()))?;
    let key = format!("content-{}", crate::now_micros());
    let size = bytes.len() as i64;
    conn.execute(
        "INSERT INTO span_content (key, content, byte_size) VALUES (?1, ?2, ?3)",
        params![key, bytes, size],
    )?;
    Ok(key)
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
             FROM traces WHERE session_id = ?1 ORDER BY started_at DESC LIMIT ?2",
            vec![Box::new(sid.to_string()) as _, Box::new(limit) as _],
        ),
        None => (
            "SELECT id, session_id, title, tags, started_at, finished_at, status
             FROM traces ORDER BY started_at DESC LIMIT ?1",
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

/// Per-tool call/error counts for the reliability dashboard.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolReliability {
    pub tool_name: String,
    pub calls: i64,
    pub errors: i64,
}

/// Aggregate reliability statistics over the whole trace database.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReliabilitySummary {
    pub traces_total: i64,
    pub traces_failed: i64,
    pub spans_total: i64,
    pub spans_error: i64,
    /// (error_category letter, count) pairs, busiest first.
    pub by_category: Vec<(String, i64)>,
    /// Per-tool counts, most errors first.
    pub tools: Vec<ToolReliability>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
}

/// Compute the dashboard aggregates in a handful of grouped queries.
pub fn reliability_summary(conn: &Connection) -> Result<ReliabilitySummary, StorageError> {
    let (traces_total, traces_failed): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(status = 'failed'), 0) FROM traces",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let (spans_total, spans_error): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(status = 'error'), 0) FROM spans",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    let by_category = {
        let mut stmt = conn.prepare(
            "SELECT error_category, COUNT(*) FROM spans
             WHERE error_category IS NOT NULL
             GROUP BY error_category ORDER BY COUNT(*) DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut pairs = Vec::new();
        for row in rows {
            pairs.push(row?);
        }
        pairs
    };

    let tools = {
        let mut stmt = conn.prepare(
            "SELECT name, COUNT(*), COALESCE(SUM(status = 'error'), 0) FROM spans
             WHERE kind = 'tool' GROUP BY name",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut tools = Vec::new();
        for row in rows {
            let (name, calls, errors) = row?;
            tools.push(ToolReliability {
                tool_name: name.strip_prefix("tool:").unwrap_or(&name).to_owned(),
                calls,
                errors,
            });
        }
        tools.sort_by(|a, b| b.errors.cmp(&a.errors).then(b.calls.cmp(&a.calls)));
        tools
    };

    // Generation token totals live in the attributes JSON; sum defensively
    // (missing/malformed fields count as zero).
    let (mut input_tokens, mut output_tokens, mut cache_read_tokens) = (0i64, 0i64, 0i64);
    {
        let mut stmt = conn.prepare("SELECT attributes FROM spans WHERE kind = 'generation'")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let Ok(attributes) = row else { continue };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&attributes) else {
                continue;
            };
            let field = |key: &str| {
                value
                    .get(key)
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0)
            };
            input_tokens += field("inputTokens");
            output_tokens += field("outputTokens");
            cache_read_tokens += field("cacheReadTokens");
        }
    }

    Ok(ReliabilitySummary {
        traces_total,
        traces_failed,
        spans_total,
        spans_error,
        by_category,
        tools,
        input_tokens,
        output_tokens,
        cache_read_tokens,
    })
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

/// Load all spans for a trace, ordered by start time.
pub fn load_spans(conn: &Connection, trace_id: &str) -> Result<Vec<Span>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, trace_id, parent_id, kind, name, status, started_at, finished_at,
         input, output, attributes, events, error_kind, error_message, error_category,
         recovery_action
         FROM spans WHERE trace_id = ?1 ORDER BY started_at",
    )?;
    let rows = stmt.query_map(params![trace_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, i64>(6)?,
            row.get::<_, Option<i64>>(7)?,
            row.get::<_, Option<String>>(8)?,
            row.get::<_, Option<String>>(9)?,
            row.get::<_, String>(10)?,
            row.get::<_, String>(11)?,
            row.get::<_, Option<String>>(12)?,
            row.get::<_, Option<String>>(13)?,
            row.get::<_, Option<String>>(14)?,
            row.get::<_, Option<String>>(15)?,
        ))
    })?;

    let mut spans = Vec::new();
    for row in rows {
        let (
            id,
            trace_id,
            parent_id,
            _kind_tag,
            name,
            status_str,
            started_at,
            finished_at,
            input_raw,
            output_raw,
            attributes_str,
            events_str,
            error_kind,
            error_message,
            error_category_code,
            recovery_action_str,
        ) = row?;

        let kind: SpanKind = serde_json::from_str(&attributes_str)
            .map_err(|e| StorageError::Serde(e.to_string()))?;
        let events: Vec<SpanEvent> =
            serde_json::from_str(&events_str).map_err(|e| StorageError::Serde(e.to_string()))?;
        let status = parse_span_status(&status_str);

        // Rows written before sanitization existed must not leak either, so
        // payloads are sanitized again on the way out.
        // Ref rows store only the span_content key in the input/output
        // column; resolve those back instead of parsing the key as JSON
        // (which silently turned every large payload into Null).
        let resolve = |raw: &Option<String>| -> Option<(ContentSource, serde_json::Value)> {
            let raw = raw.as_deref()?;
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
                return Some((ContentSource::Inline, value));
            }
            load_ref_from(conn, raw).map(|value| (ContentSource::Ref, value))
        };
        let resolved_input = resolve(&input_raw);
        let resolved_output = resolve(&output_raw);
        let mut input_value = resolved_input
            .as_ref()
            .map(|(_, value)| value.clone())
            .unwrap_or(serde_json::Value::Null);
        let mut output_value = resolved_output
            .as_ref()
            .map(|(_, value)| value.clone())
            .unwrap_or(serde_json::Value::Null);
        sanitize_value(&mut input_value);
        sanitize_value(&mut output_value);
        let input = resolved_input.map(|(source, _)| SpanContent {
            source,
            value: input_value,
        });
        let output = resolved_output.map(|(source, _)| SpanContent {
            source,
            value: output_value,
        });

        let category = error_category_code
            .as_deref()
            .map(ErrorCategory::from_code)
            .unwrap_or(ErrorCategory::Unknown);
        let recovery = recovery_action_str
            .as_deref()
            .map(RecoveryAction::from_storage_str)
            .unwrap_or(RecoveryAction::None);

        let error = match (error_kind, error_message) {
            (Some(kind), Some(message)) => Some(SpanError {
                kind,
                message,
                category,
                recovery_action: recovery,
            }),
            _ => None,
        };

        spans.push(Span {
            id,
            trace_id,
            parent_id,
            kind,
            name,
            status,
            started_at,
            finished_at,
            input,
            output,
            events,
            error_category: error.as_ref().map(|e| e.category),
            recovery_action: error.as_ref().map(|e| e.recovery_action),
            error,
        });
    }
    Ok(spans)
}

fn status_to_str(status: TraceStatus) -> &'static str {
    match status {
        TraceStatus::Running => "running",
        TraceStatus::Completed => "completed",
        TraceStatus::Failed => "failed",
        TraceStatus::Cancelled => "cancelled",
    }
}

fn span_status_to_str(status: SpanStatus) -> &'static str {
    match status {
        SpanStatus::Unset => "unset",
        SpanStatus::Ok => "ok",
        SpanStatus::Error => "error",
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

fn parse_span_status(s: &str) -> SpanStatus {
    match s {
        "ok" => SpanStatus::Ok,
        "error" => SpanStatus::Error,
        _ => SpanStatus::Unset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn sample_trace() -> Trace {
        Trace {
            id: "trace-1".into(),
            session_id: Some("session-1".into()),
            title: Some("test".into()),
            tags: vec!["test".into()],
            started_at: 1000,
            finished_at: None,
            status: TraceStatus::Running,
        }
    }

    fn sample_span() -> Span {
        Span {
            id: "span-1".into(),
            trace_id: "trace-1".into(),
            parent_id: None,
            kind: SpanKind::Agent,
            name: "agent-loop".into(),
            status: SpanStatus::Ok,
            started_at: 1000,
            finished_at: Some(2000),
            input: Some(make_content(serde_json::json!({"prompt": "hello"}))),
            output: Some(make_content(serde_json::json!({"text": "world"}))),
            events: vec![],
            error: None,
            error_category: None,
            recovery_action: None,
        }
    }

    #[test]
    fn migration_creates_all_tables() {
        let conn = open_in_memory().expect("opens");
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .expect("prepares")
            .query_map([], |row| row.get(0))
            .expect("queries")
            .filter_map(Result::ok)
            .collect();
        assert!(tables.contains(&"traces".to_string()));
        assert!(tables.contains(&"spans".to_string()));
        assert!(tables.contains(&"span_content".to_string()));
        assert!(tables.contains(&"schema_version".to_string()));
    }

    #[test]
    fn insert_and_load_trace() {
        let conn = open_in_memory().expect("opens");
        let trace = sample_trace();
        insert_trace(&conn, &trace).expect("inserts");

        let loaded = load_trace(&conn, "trace-1").expect("loads");
        assert!(loaded.is_some());
        let loaded = loaded.unwrap();
        assert_eq!(loaded.id, "trace-1");
        assert_eq!(loaded.session_id, Some("session-1".into()));
        assert_eq!(loaded.status, TraceStatus::Running);
    }

    #[test]
    fn finish_trace_updates_status() {
        let conn = open_in_memory().expect("opens");
        insert_trace(&conn, &sample_trace()).expect("inserts");
        finish_trace(&conn, "trace-1", TraceStatus::Completed, 5000).expect("finishes");

        let loaded = load_trace(&conn, "trace-1").expect("loads").unwrap();
        assert_eq!(loaded.status, TraceStatus::Completed);
        assert_eq!(loaded.finished_at, Some(5000));
    }

    #[test]
    fn insert_and_load_span() {
        let conn = open_in_memory().expect("opens");
        insert_trace(&conn, &sample_trace()).expect("inserts");
        insert_span(&conn, &sample_span()).expect("inserts");

        let spans = load_spans(&conn, "trace-1").expect("loads");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].id, "span-1");
        assert_eq!(spans[0].name, "agent-loop");
        assert_eq!(spans[0].status, SpanStatus::Ok);
    }

    #[test]
    fn list_traces_orders_newest_first() {
        let conn = open_in_memory().expect("opens");
        let mut t1 = sample_trace();
        t1.id = "trace-1".into();
        t1.started_at = 1000;
        let t2 = Trace {
            id: "trace-2".into(),
            session_id: Some("session-1".into()),
            title: Some("second".into()),
            tags: vec![],
            started_at: 2000,
            finished_at: None,
            status: TraceStatus::Running,
        };
        insert_trace(&conn, &t1).expect("inserts t1");
        insert_trace(&conn, &t2).expect("inserts t2");

        let traces = list_traces(&conn, Some("session-1"), 10).expect("lists");
        assert_eq!(traces.len(), 2);
        assert_eq!(traces[0].id, "trace-2");
        assert_eq!(traces[1].id, "trace-1");
    }

    #[test]
    fn span_with_error_round_trips() {
        let conn = open_in_memory().expect("opens");
        insert_trace(&conn, &sample_trace()).expect("inserts");

        let span = Span {
            id: "span-err".into(),
            trace_id: "trace-1".into(),
            parent_id: None,
            kind: SpanKind::Tool(ToolAttrs {
                tool_name: "bash".into(),
                exit_code: Some(1),
                is_error: true,
            }),
            name: "tool-call".into(),
            status: SpanStatus::Error,
            started_at: 1000,
            finished_at: Some(2000),
            input: None,
            output: None,
            events: vec![],
            error: Some(SpanError {
                kind: "exit-code".into(),
                message: "exited with 1".into(),
                category: ErrorCategory::ExecutionFailure,
                recovery_action: RecoveryAction::None,
            }),
            error_category: Some(ErrorCategory::ExecutionFailure),
            recovery_action: Some(RecoveryAction::None),
        };
        insert_span(&conn, &span).expect("inserts");

        let loaded = load_spans(&conn, "trace-1").expect("loads");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].status, SpanStatus::Error);
        assert!(loaded[0].error.is_some());
        assert_eq!(loaded[0].error.as_ref().unwrap().kind, "exit-code");
    }

    #[test]
    fn reliability_summary_aggregates() {
        let conn = open_in_memory().expect("opens");
        insert_trace(&conn, &sample_trace()).expect("inserts");

        let ok_tool = Span {
            id: "span-ok".into(),
            trace_id: "trace-1".into(),
            parent_id: None,
            kind: SpanKind::Tool(ToolAttrs {
                tool_name: "bash".into(),
                exit_code: Some(0),
                is_error: false,
            }),
            name: "tool:bash".into(),
            status: SpanStatus::Ok,
            started_at: 1000,
            finished_at: Some(2000),
            input: None,
            output: None,
            events: vec![],
            error: None,
            error_category: None,
            recovery_action: None,
        };
        let mut failed_tool = ok_tool.clone();
        failed_tool.id = "span-err2".into();
        failed_tool.status = SpanStatus::Error;
        failed_tool.error = Some(SpanError {
            kind: "tool-error".into(),
            message: "timed out".into(),
            category: ErrorCategory::Timeout,
            recovery_action: RecoveryAction::None,
        });
        failed_tool.error_category = Some(ErrorCategory::Timeout);
        failed_tool.recovery_action = Some(RecoveryAction::None);
        let generation = Span {
            id: "span-gen".into(),
            trace_id: "trace-1".into(),
            parent_id: None,
            kind: SpanKind::Generation(GenerationAttrs {
                provider: "openai".into(),
                model_name: "gpt-4".into(),
                input_tokens: Some(100),
                output_tokens: Some(40),
                cache_read_tokens: Some(25),
                cache_write_tokens: None,
                cost: None,
                finish_reason: None,
            }),
            name: "generation:gpt-4".into(),
            status: SpanStatus::Ok,
            started_at: 900,
            finished_at: Some(1900),
            input: None,
            output: None,
            events: vec![],
            error: None,
            error_category: None,
            recovery_action: None,
        };
        insert_span(&conn, &ok_tool).expect("ok span");
        insert_span(&conn, &failed_tool).expect("err span");
        insert_span(&conn, &generation).expect("gen span");

        let summary = reliability_summary(&conn).expect("summary");
        assert_eq!(summary.traces_total, 1);
        assert_eq!(summary.spans_total, 3);
        assert_eq!(summary.spans_error, 1);
        assert_eq!(summary.by_category, vec![("D".to_owned(), 1)]);
        assert_eq!(summary.tools.len(), 1);
        assert_eq!(summary.tools[0].tool_name, "bash");
        assert_eq!(summary.tools[0].calls, 2);
        assert_eq!(summary.tools[0].errors, 1);
        assert_eq!(summary.input_tokens, 100);
        assert_eq!(summary.output_tokens, 40);
        assert_eq!(summary.cache_read_tokens, 25);
    }
}
