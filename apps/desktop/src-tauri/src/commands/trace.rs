//! Trace reading commands: list traces and load trace details from SQLite.
//!
//! The trace database lives at `<app_data>/traces.db`. Every command opens it
//! on demand (SQLite WAL mode makes this cheap) and returns domain types the
//! renderer can display without knowing about the storage layer.

use tauri::Manager;

use minds_agent_trace::storage;
use minds_agent_trace::{Span, Trace};

/// A trace summary for the list view.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceSummary {
    pub id: String,
    pub session_id: Option<String>,
    pub title: Option<String>,
    pub status: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub span_count: i64,
}

/// A fully loaded trace with its spans.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceDetail {
    pub trace: Trace,
    pub spans: Vec<Span>,
}

fn trace_db_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join("traces.db"))
        .map_err(|error| format!("无法获取数据目录：{error}"))
}

/// List recent traces, newest first.
#[tauri::command]
pub fn list_traces(
    app: tauri::AppHandle,
    session_id: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<TraceSummary>, String> {
    let path = trace_db_path(&app)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    let conn = storage::open(&path).map_err(|error| format!("打开 trace 数据库失败：{error}"))?;
    let traces = storage::list_traces(
        &conn,
        session_id.as_deref(),
        limit.unwrap_or(50).clamp(1, 500),
    )
    .map_err(|error| format!("读取 trace 列表失败：{error}"))?;

    let mut summaries = Vec::with_capacity(traces.len());
    for trace in traces {
        let span_count = storage::count_spans(&conn, &trace.id)
            .map_err(|error| format!("统计 span 失败：{error}"))?;
        summaries.push(TraceSummary {
            id: trace.id,
            session_id: trace.session_id,
            title: trace.title,
            status: format!("{:?}", trace.status).to_lowercase(),
            started_at: trace.started_at,
            finished_at: trace.finished_at,
            span_count,
        });
    }
    Ok(summaries)
}

/// Load a trace with all its spans.
#[tauri::command]
pub fn load_trace(app: tauri::AppHandle, trace_id: String) -> Result<TraceDetail, String> {
    let path = trace_db_path(&app)?;
    let conn = storage::open(&path).map_err(|error| format!("打开 trace 数据库失败：{error}"))?;
    let trace = storage::load_trace(&conn, &trace_id)
        .map_err(|error| format!("读取 trace 失败：{error}"))?
        .ok_or_else(|| format!("trace {trace_id} 不存在"))?;
    let spans = storage::load_spans(&conn, &trace_id)
        .map_err(|error| format!("读取 span 失败：{error}"))?;
    Ok(TraceDetail { trace, spans })
}

/// Aggregate reliability statistics for the dashboard (roadmap Phase 5).
#[tauri::command]
pub fn trace_reliability(
    app: tauri::AppHandle,
) -> Result<minds_agent_trace::storage::ReliabilitySummary, String> {
    let path = trace_db_path(&app)?;
    if !path.exists() {
        return Ok(minds_agent_trace::storage::ReliabilitySummary {
            traces_total: 0,
            traces_failed: 0,
            spans_total: 0,
            spans_error: 0,
            by_category: Vec::new(),
            tools: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
        });
    }
    let conn = storage::open(&path).map_err(|error| format!("打开 trace 数据库失败：{error}"))?;
    storage::reliability_summary(&conn).map_err(|error| format!("读取可靠性统计失败：{error}"))
}
