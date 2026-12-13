use rusqlite::Connection;

use super::StorageError;
use crate::{
    SpanEvent, SpanKind,
    usage::{Samples, TurnUsage},
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolReliability {
    pub tool_name: String,
    pub calls: i64,
    pub errors: i64,
}

/// Totals cover only traces with measured usage. Unknown counters remain null.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReliabilitySummary {
    pub traces_total: i64,
    pub traces_completed: i64,
    pub traces_failed: i64,
    pub traces_cancelled: i64,
    pub traces_with_usage: i64,
    pub spans_total: i64,
    pub spans_error: i64,
    pub by_category: Vec<(String, i64)>,
    pub tools: Vec<ToolReliability>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}

/// All groups share a SQLite snapshot, even while a new turn is committed.
pub fn reliability_summary(conn: &Connection) -> Result<ReliabilitySummary, StorageError> {
    let txn = conn.unchecked_transaction()?;
    let (traces_total, traces_completed, traces_failed, traces_cancelled) = txn.query_row(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE status='completed'),
            COUNT(*) FILTER (WHERE status='failed'), COUNT(*) FILTER (WHERE status='cancelled')
         FROM traces",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let (spans_total, spans_error) = txn.query_row(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE status='error') FROM spans",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let by_category = {
        let mut stmt = txn.prepare(
            "SELECT COALESCE(error_category, 'J'), COUNT(*) FROM spans WHERE status='error'
             GROUP BY 1 ORDER BY COUNT(*) DESC, 1",
        )?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?
    };
    let tools = {
        let mut stmt = txn.prepare(
            "SELECT name, COUNT(*), COUNT(*) FILTER (WHERE status='error')
             FROM spans WHERE kind='tool' GROUP BY name ORDER BY 3 DESC, 2 DESC, name",
        )?;
        stmt.query_map([], |row| {
            let name: String = row.get(0)?;
            Ok(ToolReliability {
                tool_name: name.strip_prefix("tool:").unwrap_or(&name).to_owned(),
                calls: row.get(1)?,
                errors: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?
    };

    let (traces_with_usage, usage) = totals(&txn)?;
    txn.commit()?;
    Ok(ReliabilitySummary {
        traces_total,
        traces_completed,
        traces_failed,
        traces_cancelled,
        traces_with_usage,
        spans_total,
        spans_error,
        by_category,
        tools,
        input_tokens: usage.input_tokens,
        output_tokens: usage.output_tokens,
        cache_read_tokens: usage.cache_read_tokens,
        cache_write_tokens: usage.cache_write_tokens,
        total_tokens: usage.total_tokens,
    })
}

/// Stream one trace at a time. No tool payloads or nested agent totals.
fn totals(conn: &Connection) -> Result<(i64, TurnUsage), StorageError> {
    let mut stmt = conn.prepare(
        "SELECT trace_id, kind, CASE WHEN kind='agent' THEN events ELSE attributes END
         FROM spans WHERE kind='generation' OR (kind='agent' AND parent_id IS NULL)
         ORDER BY trace_id, started_at, id",
    )?;
    let mut rows = stmt.query([])?;
    let mut count = 0;
    let mut total: Option<TurnUsage> = None;
    let mut add = |samples: Samples| {
        if let Some(turn) = samples.finish() {
            count += 1;
            total = Some(total.map_or(turn, |t| t.plus(turn)));
        }
    };
    let mut samples = Samples::default();
    let mut current = None;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if current.as_ref() != Some(&id) {
            add(std::mem::take(&mut samples));
            current = Some(id);
        }
        let kind: String = row.get(1)?;
        let json: String = row.get(2)?;
        if kind == "agent" {
            match serde_json::from_str::<Vec<SpanEvent>>(&json) {
                Ok(events) => samples.agent(&events),
                Err(_) => samples.invalid(),
            }
        } else {
            match serde_json::from_str::<SpanKind>(&json) {
                Ok(SpanKind::Generation(attrs)) => samples.generation(&attrs),
                _ => samples.invalid(),
            }
        }
    }
    add(samples);
    Ok((count, total.unwrap_or_default()))
}
