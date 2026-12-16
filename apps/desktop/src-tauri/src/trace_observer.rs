//! Per-session capture. SQLite writes run on a single ordered worker.
//! Queries and graceful session teardown drain earlier writes, never the pump.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use minds_agent_trace::recorder::TraceRecorder;
use minds_agent_trace::usage::TurnUsage;
use minds_agent_trace::{Span, SpanStatus, Trace, TraceStatus, storage};
use minds_runtime::domain::{
    RuntimeEvent, StopReason, ToolCallEvent, ToolCallPhase, TurnStatus, UsageReport,
};

/// Apply the same redaction before delivery, replay and persistence.
pub(crate) fn redact_failure(event: &mut RuntimeEvent) {
    use minds_agent_trace::sanitize::sanitize_text;
    match event {
        RuntimeEvent::Notice { notice }
            if notice.level == minds_runtime::domain::NoticeLevel::Error =>
        {
            notice.message = sanitize_text(&notice.message).chars().take(1024).collect();
        }
        RuntimeEvent::ToolCall { event }
            if event.error.is_some() || event.exit_code.is_some_and(|code| code != 0) =>
        {
            event.error = event
                .error
                .as_deref()
                .map(|s| sanitize_text(s).chars().take(300).collect());
            event.output = event.output.as_deref().map(sanitize_text);
        }
        _ => {}
    }
}

enum Work {
    Write(PathBuf, Trace, Vec<Span>),
    Flush(mpsc::Sender<()>),
}

static WRITER: OnceLock<Result<mpsc::Sender<Work>, String>> = OnceLock::new();

fn writer() -> Result<&'static mpsc::Sender<Work>, String> {
    WRITER
        .get_or_init(|| {
            // Only completed turns enter the queue. A burst must not drop
            // turns or block the event pump behind an outstanding DB lock.
            let (tx, rx) = mpsc::channel();
            std::thread::Builder::new()
                .name("trace-writer".into())
                .spawn(move || {
                    for job in rx {
                        match job {
                            Work::Write(path, trace, spans) => {
                                if let Err(error) = storage::open(&path).and_then(|mut db| {
                                    storage::insert_completed(&mut db, &trace, &spans)
                                }) {
                                    crate::logging::warn(
                                        "trace",
                                        &format!("failed to persist {}: {error}", trace.id),
                                    );
                                }
                            }
                            Work::Flush(done) => {
                                let _ = done.send(());
                            }
                        }
                    }
                })
                .map_err(|error| error.to_string())?;
            Ok(tx)
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(crate) fn flush_pending() -> Result<(), String> {
    if WRITER.get().is_none() {
        return Ok(());
    }
    let (done, flushed) = mpsc::channel();
    writer()?
        .send(Work::Flush(done))
        .map_err(|e| e.to_string())?;
    flushed.recv().map_err(|e| e.to_string())
}

#[derive(Clone)]
pub struct TraceObserver {
    inner: Arc<Mutex<Session>>,
}

struct Session {
    recorder: TraceRecorder,
    db_path: PathBuf,
    session_id: String,
    agent: Option<String>,
    turn_id: Option<String>,
    closed: HashSet<String>,
    stopped: bool,
    last_error: Option<(String, Option<String>)>,
}

impl TraceObserver {
    pub fn new(session_id: String, db_path: PathBuf) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Session {
                recorder: TraceRecorder::new(),
                db_path,
                session_id,
                agent: None,
                turn_id: None,
                closed: HashSet::new(),
                stopped: false,
                last_error: None,
            })),
        }
    }

    pub fn observe(&self, event: &RuntimeEvent) {
        let Ok(mut session) = self.inner.lock() else {
            return;
        };
        match event {
            RuntimeEvent::Bound { .. } if session.stopped => session.restart(),
            RuntimeEvent::TurnStarted { turn_id } => {
                if session.stopped {
                    session.restart();
                }
                if session.closed.contains(turn_id) || session.turn_id.as_ref() == Some(turn_id) {
                    return;
                }
                if session.agent.is_some() {
                    session.finish(TraceStatus::Cancelled, None);
                }
                session.last_error = None;
                session.begin(Some(turn_id));
            }
            RuntimeEvent::ToolCall { event } if !session.stopped => session.tool(event),
            RuntimeEvent::TurnYielded {
                turn_id,
                status,
                usage,
            } if !session.stopped => {
                if session.closed.contains(turn_id)
                    || session.turn_id.as_ref().is_some_and(|id| id != turn_id)
                {
                    return;
                }
                // Older streams can omit TurnStarted. Preserve the actual yield
                // and any observed tool calls without inventing a model call.
                if session.agent.is_none() {
                    session.begin(Some(turn_id));
                }
                session.turn_id = Some(turn_id.clone());
                let status = match status {
                    TurnStatus::Completed => TraceStatus::Completed,
                    TurnStatus::Failed => TraceStatus::Failed,
                    TurnStatus::Aborted => TraceStatus::Cancelled,
                };
                session.finish(status, usage.as_ref());
            }
            RuntimeEvent::Notice { notice }
                if !session.stopped
                    && notice.level == minds_runtime::domain::NoticeLevel::Error =>
            {
                session.last_error = Some((notice.message.clone(), notice.code.clone()));
            }
            RuntimeEvent::Stopped { reason } => {
                let status = match reason {
                    StopReason::Crashed => TraceStatus::Failed,
                    StopReason::Shutdown | StopReason::Restarted => TraceStatus::Cancelled,
                };
                if status == TraceStatus::Failed && session.last_error.is_none() {
                    session.last_error = Some((
                        "引擎连接中断，请重新连接后重试。".into(),
                        Some("runtime.disconnected".into()),
                    ));
                }
                session.finish(status, None);
                session.stopped = true;
            }
            _ => {}
        }
    }
}

impl Session {
    fn restart(&mut self) {
        self.closed.clear();
        self.stopped = false;
    }

    fn begin(&mut self, id: Option<&str>) {
        self.turn_id = id.map(String::from);
        self.recorder
            .begin_trace(Some(self.session_id.clone()), self.turn_id.clone());
        self.agent = self.recorder.begin_agent_span(id.unwrap_or("agent"));
    }

    fn tool(&mut self, event: &ToolCallEvent) {
        match event.phase {
            ToolCallPhase::Started => {
                if self.agent.is_none() {
                    self.begin(None);
                }
                self.recorder.begin_tool_span(
                    self.agent.as_deref(),
                    &event.call_id,
                    &event.tool,
                    event.input.as_ref(),
                );
            }
            ToolCallPhase::Finished => {
                let is_error =
                    event.error.is_some() || event.exit_code.is_some_and(|code| code != 0);
                let output = event
                    .output
                    .as_ref()
                    .map(|text| serde_json::Value::String(text.clone()));
                self.recorder.finish_tool_span_with_evidence(
                    &event.call_id,
                    event.exit_code,
                    is_error,
                    output.as_ref(),
                    event.error.as_deref(),
                    None,
                );
            }
            ToolCallPhase::Updated | ToolCallPhase::RequiresAction => {}
        }
    }

    fn finish(&mut self, status: TraceStatus, usage: Option<&UsageReport>) {
        let Some(agent) = self.agent.take() else {
            return;
        };
        if let Some(u) = usage {
            // This is the delta for the whole turn, not the session total.
            self.recorder.record_turn_usage(
                &agent,
                &TurnUsage {
                    input_tokens: Some(u.input_tokens),
                    output_tokens: Some(u.output_tokens),
                    cache_read_tokens: u.cache_read_tokens,
                    cache_write_tokens: Some(u.cache_write_tokens),
                    total_tokens: Some(u.total_tokens),
                },
            );
        }
        let span_status = match status {
            TraceStatus::Completed => SpanStatus::Ok,
            TraceStatus::Failed => SpanStatus::Error,
            _ => SpanStatus::Unset,
        };
        let last_error = self.last_error.take();
        match (status, &last_error) {
            (TraceStatus::Failed, Some((message, code))) => {
                let kind = match code.as_deref() {
                    Some("model.retryable") => "provider-retryable",
                    Some("model.access-denied" | "model.rejected" | "model.error") => {
                        "provider-error"
                    }
                    Some("runtime.disconnected") => "transport",
                    _ => "turn-error",
                };
                self.recorder
                    .finish_agent_span_with_error(&agent, kind, message, code.as_deref());
            }
            (TraceStatus::Failed, None) => self.recorder.finish_agent_span_with_error(
                &agent,
                "turn-error",
                "本轮失败，引擎未提供详细原因。",
                None,
            ),
            _ => self.recorder.finish_agent_span(&agent, span_status),
        }
        self.recorder.finish_trace(status);
        if let Some((mut trace, spans)) = self.recorder.take_completed() {
            if let Some(id) = self.turn_id.take() {
                trace.title = Some(id.clone());
                self.closed.insert(id);
            }
            if let Err(error) = writer().and_then(|tx| {
                tx.send(Work::Write(self.db_path.clone(), trace, spans))
                    .map_err(|e| e.to_string())
            }) {
                crate::logging::warn("trace", &format!("trace write queue unavailable: {error}"));
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Err(error) = flush_pending() {
            crate::logging::warn("trace", &error);
        }
    }
}
