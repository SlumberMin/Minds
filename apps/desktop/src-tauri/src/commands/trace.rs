//! Read a consistent snapshot after the trace writer has drained all earlier
//! turns. The IPC future never waits for SQLite on the UI thread.

use std::path::Path;
use tauri::Manager;

use crate::trace_observer::flush_pending;
use minds_agent_trace::{Span, Trace, TraceStatus, storage, usage};

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceSummary {
    pub id: String,
    pub session_id: Option<String>,
    pub title: Option<String>,
    pub status: TraceStatus,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub span_count: i64,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceDetail {
    pub trace: Trace,
    pub spans: Vec<Span>,
    pub usage: Option<usage::TurnUsage>,
}

async fn read_after_writes<T: Send + 'static>(
    app: tauri::AppHandle,
    read: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let path = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("无法获取数据目录：{error}"))?
        .join("traces.db");
    tauri::async_runtime::spawn_blocking(move || {
        flush_pending()?;
        read(&path)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_traces(
    app: tauri::AppHandle,
    session_id: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<TraceSummary>, String> {
    read_after_writes(app, move |path| {
        summaries(
            path,
            session_id.as_deref(),
            limit.unwrap_or(50).clamp(1, 500),
        )
    })
    .await
}

fn summaries(
    path: &Path,
    session_id: Option<&str>,
    limit: i64,
) -> Result<Vec<TraceSummary>, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(Vec::new());
    }
    let conn = storage::open(path).map_err(|error| format!("打开 trace 数据库失败：{error}"))?;
    let traces = storage::list_traces(&conn, session_id, limit)
        .map_err(|error| format!("读取 trace 列表失败：{error}"))?;
    traces
        .into_iter()
        .map(|trace| {
            let span_count = storage::count_spans(&conn, &trace.id)
                .map_err(|error| format!("统计 span 失败：{error}"))?;
            Ok(TraceSummary {
                id: trace.id,
                session_id: trace.session_id,
                title: trace.title,
                status: trace.status,
                started_at: trace.started_at,
                finished_at: trace.finished_at,
                span_count,
            })
        })
        .collect()
}

#[tauri::command]
pub async fn load_trace(app: tauri::AppHandle, trace_id: String) -> Result<TraceDetail, String> {
    read_after_writes(app, move |path| detail(path, &trace_id)).await
}

fn detail(path: &Path, trace_id: &str) -> Result<TraceDetail, String> {
    let conn = storage::open(path).map_err(|error| format!("打开 trace 数据库失败：{error}"))?;
    let trace = storage::load_trace(&conn, trace_id)
        .map_err(|error| format!("读取 trace 失败：{error}"))?
        .ok_or_else(|| format!("trace {trace_id} 不存在"))?;
    let spans =
        storage::load_spans(&conn, trace_id).map_err(|error| format!("读取 span 失败：{error}"))?;
    let usage = usage::for_trace(&spans);
    Ok(TraceDetail {
        trace,
        spans,
        usage,
    })
}

#[tauri::command]
pub async fn trace_reliability(
    app: tauri::AppHandle,
) -> Result<storage::ReliabilitySummary, String> {
    read_after_writes(app, reliability).await
}

fn reliability(path: &Path) -> Result<storage::ReliabilitySummary, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(storage::ReliabilitySummary::default());
    }
    let conn = storage::open(path).map_err(|error| format!("打开 trace 数据库失败：{error}"))?;
    storage::reliability_summary(&conn).map_err(|error| format!("读取可靠性统计失败：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace_observer::TraceObserver;
    use minds_runtime::domain::{RuntimeEvent, StopReason, TurnStatus, UsageCost, UsageReport};
    use std::path::PathBuf;

    struct Db(PathBuf);

    impl Db {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("minds-trace-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir.join("traces.db"))
        }

        fn observer(&self) -> TraceObserver {
            TraceObserver::new("s".into(), self.0.clone())
        }
    }

    impl Drop for Db {
        fn drop(&mut self) {
            std::fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
        }
    }

    fn start(o: &TraceObserver, id: &str) {
        o.observe(&RuntimeEvent::TurnStarted { turn_id: id.into() });
    }

    fn end(o: &TraceObserver, id: &str, status: TurnStatus, measured: bool) {
        o.observe(&RuntimeEvent::TurnYielded {
            turn_id: id.into(),
            status,
            usage: measured.then_some(UsageReport {
                input_tokens: 100,
                output_tokens: 20,
                cache_read_tokens: Some(45),
                cache_write_tokens: 0,
                total_tokens: 165,
                cost: UsageCost {
                    input: 0.0,
                    output: 0.0,
                    cache_read: 0.0,
                    cache_write: 0.0,
                    total: 0.0,
                },
            }),
        });
    }

    #[test]
    fn observer_replay_reopens_database_and_round_trips_ipc() {
        let db = Db::new();
        assert_eq!(reliability(&db.0).unwrap().input_tokens, None);
        let o = db.observer();
        start(&o, "one");
        start(&o, "one");
        end(&o, "one", TurnStatus::Completed, true);
        end(&o, "one", TurnStatus::Completed, true);
        start(&o, "two");
        end(&o, "one", TurnStatus::Failed, true);
        end(&o, "two", TurnStatus::Aborted, false);
        start(&o, "three");
        end(&o, "three", TurnStatus::Failed, false);
        flush_pending().unwrap();

        let list = summaries(&db.0, Some("s"), 100).unwrap();
        assert_eq!(list.len(), 3);
        let first = list
            .iter()
            .find(|t| t.title.as_deref() == Some("one"))
            .unwrap();
        let first_detail = detail(&db.0, &first.id).unwrap();
        assert_eq!(first_detail.usage.unwrap().input_tokens, Some(100));
        assert_eq!(first_detail.spans.len(), 1);
        let second = list
            .iter()
            .find(|t| t.status == TraceStatus::Cancelled)
            .unwrap();
        assert_eq!(detail(&db.0, &second.id).unwrap().usage, None);
        let report = reliability(&db.0).unwrap();
        // TypeScript replays this same DTO. Normalize only generated ids and clocks.
        let mut dto = serde_json::json!({
            "summary": report,
            "list": [first],
            "detail": first_detail,
        });
        for path in ["/list/0", "/detail/trace", "/detail/spans/0"] {
            let entry = dto.pointer_mut(path).unwrap();
            entry["id"] = "trace-1".into();
            entry["startedAt"] = 1000.into();
            entry["finishedAt"] = 2000.into();
        }
        let root = &mut dto["detail"]["spans"][0];
        root["id"] = "span-1".into();
        root["traceId"] = "trace-1".into();
        root["events"][0]["timestamp"] = 1900.into();
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../src/features/trace/model/trace-ipc.fixture.json"
        ))
        .unwrap();
        assert_eq!(dto, fixture);
    }

    #[test]
    fn hard_stop_and_missing_start_cannot_double_count_or_mark_cancellation_failed() {
        let db = Db::new();
        let o = db.observer();
        end(&o, "legacy", TurnStatus::Completed, true);
        end(&o, "legacy", TurnStatus::Completed, true);
        start(&o, "cancel");
        end(&o, "cancel", TurnStatus::Aborted, true);
        start(&o, "shutdown");
        o.observe(&RuntimeEvent::Stopped {
            reason: StopReason::Shutdown,
        });
        end(&o, "shutdown", TurnStatus::Completed, true);
        start(&o, "crash");
        o.observe(&RuntimeEvent::Stopped {
            reason: StopReason::Crashed,
        });
        drop(o);
        let report = reliability(&db.0).unwrap();
        assert_eq!(report.traces_total, 4);
        assert_eq!(report.traces_cancelled, 2);
        assert_eq!(report.traces_completed, 1);
        assert_eq!(report.traces_failed, 1);
        assert_eq!(report.traces_with_usage, 2);
        assert_eq!(report.input_tokens, Some(200));
        assert_eq!(report.output_tokens, Some(40));
        assert_eq!(report.cache_read_tokens, Some(90));
        assert_eq!(report.spans_error, 1);
    }

    #[test]
    fn failed_turn_and_tool_evidence_survive_a_database_round_trip() {
        use minds_agent_trace::ErrorCategory;
        use minds_runtime::domain::{Notice, NoticeLevel, ToolCallEvent, ToolCallPhase};
        let db = Db::new();
        let o = db.observer();
        start(&o, "failure");
        for (id, reason, exit) in [
            ("a", "command not found", 127),
            ("b", "permission denied", 13),
        ] {
            for phase in [ToolCallPhase::Started, ToolCallPhase::Finished] {
                let done = phase == ToolCallPhase::Finished;
                o.observe(&RuntimeEvent::ToolCall {
                    event: ToolCallEvent {
                        call_id: id.into(),
                        tool: "bash".into(),
                        phase,
                        input: (!done).then(|| serde_json::json!({"command":"never-save-this"})),
                        output: done
                            .then(|| format!("{}\n{reason} token=top-secret", "测".repeat(4000))),
                        error: done.then(|| format!("{reason} token=top-secret")),
                        exit_code: done.then_some(exit),
                    },
                });
            }
        }
        o.observe(&RuntimeEvent::Notice {
            notice: Notice {
                level: NoticeLevel::Error,
                message: "403 RegionError token=top-secret".into(),
                code: Some("model.access-denied".into()),
            },
        });
        end(&o, "failure", TurnStatus::Failed, false);
        flush_pending().unwrap();
        let list = summaries(&db.0, None, 1).unwrap();
        let spans = detail(&db.0, &list[0].id).unwrap().spans;
        assert_eq!(spans.len(), 3);
        let json = serde_json::to_string(&spans).unwrap();
        assert!(!json.contains("top-secret") && !json.contains("never-save-this"));
        for (category, reason) in [
            (ErrorCategory::EnvironmentMissing, "command not found"),
            (ErrorCategory::PermissionDenied, "permission denied"),
            (ErrorCategory::ProviderFailure, "RegionError"),
        ] {
            let span = spans
                .iter()
                .find(|s| s.error_category == Some(category))
                .expect("distinct category");
            assert!(span.error.as_ref().unwrap().message.contains(reason));
            if category != ErrorCategory::ProviderFailure {
                let output = span.output.as_ref().unwrap().value.as_str().unwrap();
                assert!(output.contains(reason) && output.chars().count() <= 2049);
            }
        }
    }

    #[test]
    fn blocked_writer_cannot_hold_up_yield_or_lose_the_next_turn() {
        let db = Db::new();
        let conn = storage::open(&db.0).unwrap();
        conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        let o = db.observer();
        let now = std::time::Instant::now();
        // Queue more turns than a small bounded channel could hold. The
        // caller retains the database lock throughout and must not block.
        for n in 0..150 {
            let id = format!("turn-{n}");
            start(&o, &id);
            end(&o, &id, TurnStatus::Completed, n % 2 == 0);
        }
        assert!(now.elapsed() < std::time::Duration::from_secs(1));
        conn.execute_batch("ROLLBACK").unwrap();
        flush_pending().unwrap();
        let summary = reliability(&db.0).unwrap();
        assert_eq!(summary.traces_total, 150);
        assert_eq!(summary.traces_with_usage, 75);
        assert_eq!(summary.input_tokens, Some(7500));
        assert_eq!(
            summaries(&db.0, None, 1).unwrap()[0].title.as_deref(),
            Some("turn-149")
        );
    }
}
