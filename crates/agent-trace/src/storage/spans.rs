use super::StorageError;
use crate::{
    ContentSource, ErrorCategory, RecoveryAction, Span, SpanContent, SpanError, SpanEvent,
    SpanKind, SpanStatus, sanitize::sanitize_value,
};
use rusqlite::{Connection, params};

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
    let key = format!("content-{}", crate::new_id());
    let size = bytes.len() as i64;
    conn.execute(
        "INSERT INTO span_content (key, content, byte_size) VALUES (?1, ?2, ?3)",
        params![key, bytes, size],
    )?;
    Ok(key)
}

/// Load all spans for a trace, ordered by start time.
pub fn load_spans(conn: &Connection, trace_id: &str) -> Result<Vec<Span>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, trace_id, parent_id, kind, name, status, started_at, finished_at,
         input, output, attributes, events, error_kind, error_message, error_category,
         recovery_action
         FROM spans WHERE trace_id = ?1 ORDER BY started_at, id",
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

fn span_status_to_str(status: SpanStatus) -> &'static str {
    match status {
        SpanStatus::Unset => "unset",
        SpanStatus::Ok => "ok",
        SpanStatus::Error => "error",
    }
}

fn parse_span_status(s: &str) -> SpanStatus {
    match s {
        "ok" => SpanStatus::Ok,
        "error" => SpanStatus::Error,
        _ => SpanStatus::Unset,
    }
}
