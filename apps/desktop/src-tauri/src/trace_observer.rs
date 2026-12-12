//! Observes the runtime event stream and records agent traces to SQLite.
//!
//! A sidecar to the BatchSink: every event that flows through the sink is also
//! fed to a [`TraceRecorder`], which accumulates spans. When a turn completes
//! (`TurnYielded`), the finished trace and its spans are persisted to the trace
//! database. The observer never modifies events or blocks the sink — a SQLite
//! write failure is logged and discarded, not surfaced to the user.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use minds_agent_trace::recorder::TraceRecorder;
use minds_agent_trace::storage;
use minds_agent_trace::{SpanStatus, TraceStatus};
use minds_runtime::domain::{RuntimeEvent, ToolCallPhase, TurnStatus};

/// Per-session trace observer. Cloneable (wraps `Arc<Mutex<…>>`).
#[derive(Clone)]
pub struct TraceObserver {
    inner: Arc<Mutex<TraceObserverInner>>,
}

struct TraceObserverInner {
    recorder: TraceRecorder,
    db_path: PathBuf,
    session_id: String,
    /// The agent span id for the current turn, if any.
    agent_span_id: Option<String>,
}

impl TraceObserver {
    /// Create a new observer for the given session. The trace database is
    /// created (or opened) at `db_path`.
    pub fn new(session_id: String, db_path: PathBuf) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TraceObserverInner {
                recorder: TraceRecorder::new(),
                db_path,
                session_id,
                agent_span_id: None,
            })),
        }
    }

    /// Observe one runtime event. Called from the BatchSink for every event.
    pub fn observe(&self, event: &RuntimeEvent) {
        // Persistence happens after the lock is dropped: SQLite IO under the
        // observer lock would stall the session's event pump behind it.
        let pending = {
            let mut inner = match self.inner.lock() {
                Ok(inner) => inner,
                Err(_) => return,
            };
            let mut pending: Option<(
                PathBuf,
                minds_agent_trace::Trace,
                Vec<minds_agent_trace::Span>,
            )> = None;

            match event {
                RuntimeEvent::TurnStarted { turn_id } => {
                    let session_id = inner.session_id.clone();
                    inner
                        .recorder
                        .begin_trace(Some(session_id), Some(turn_id.clone()));
                    inner.agent_span_id = inner.recorder.begin_agent_span(turn_id);
                }
                RuntimeEvent::ToolCall { event: tool_event } => {
                    let parent = inner.agent_span_id.clone();
                    match tool_event.phase {
                        ToolCallPhase::Started => {
                            inner.recorder.begin_tool_span(
                                parent.as_deref(),
                                &tool_event.call_id,
                                &tool_event.tool,
                                tool_event.input.as_ref(),
                            );
                        }
                        ToolCallPhase::Finished => {
                            let is_error = tool_event.error.is_some()
                                || tool_event.exit_code.is_some_and(|code| code != 0);
                            let output = tool_event
                                .output
                                .as_ref()
                                .map(|text| serde_json::Value::String(text.clone()));
                            inner.recorder.finish_tool_span_with_evidence(
                                &tool_event.call_id,
                                tool_event.exit_code,
                                is_error,
                                output.as_ref(),
                                tool_event.error.as_deref(),
                                None,
                            );
                        }
                        ToolCallPhase::Updated | ToolCallPhase::RequiresAction => {}
                    }
                }
                RuntimeEvent::TurnYielded { status, .. } => {
                    if let Some(agent_id) = inner.agent_span_id.take() {
                        let span_status = match status {
                            TurnStatus::Completed => SpanStatus::Ok,
                            TurnStatus::Failed => SpanStatus::Error,
                            _ => SpanStatus::Unset,
                        };
                        inner.recorder.finish_agent_span(&agent_id, span_status);
                    }

                    let trace_status = match status {
                        TurnStatus::Completed => TraceStatus::Completed,
                        TurnStatus::Failed => TraceStatus::Failed,
                        _ => TraceStatus::Completed,
                    };
                    inner.recorder.finish_trace(trace_status);
                    if let Some((trace, spans)) = inner.recorder.take_completed() {
                        pending = Some((inner.db_path.clone(), trace, spans));
                    }
                }
                RuntimeEvent::Stopped { .. } => {
                    // A hard stop: close any open trace.
                    if inner.recorder.current_trace_id().is_some() {
                        inner.recorder.finish_trace(TraceStatus::Cancelled);
                        if let Some((trace, spans)) = inner.recorder.take_completed() {
                            pending = Some((inner.db_path.clone(), trace, spans));
                        }
                        inner.agent_span_id = None;
                    }
                }
                _ => {}
            }
            pending
        };
        if let Some((db_path, trace, spans)) = pending {
            persist_trace(&db_path, &trace, &spans);
        }
    }
}

fn persist_trace(
    db_path: &std::path::Path,
    trace: &minds_agent_trace::Trace,
    spans: &[minds_agent_trace::Span],
) {
    let conn = match storage::open(db_path) {
        Ok(conn) => conn,
        Err(error) => {
            crate::logging::warn("trace", &format!("failed to open trace database: {error}"));
            return;
        }
    };
    if let Err(error) = storage::insert_trace(&conn, trace) {
        crate::logging::warn("trace", &format!("failed to insert trace: {error}"));
        return;
    }
    for span in spans {
        if let Err(error) = storage::insert_span(&conn, span) {
            crate::logging::warn("trace", &format!("failed to insert span: {error}"));
        }
    }
}
