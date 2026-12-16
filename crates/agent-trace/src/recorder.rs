//! Records agent traces by observing the same event stream the translator
//! processes. The recorder is a passive observer: it does not modify events,
//! only accumulates spans. The host layer drives it alongside the translator.

use std::collections::HashMap;

use crate::{
    ErrorCategory, ErrorEvidence, GenerationAttrs, RecoveryAction, Span, SpanBuilder, SpanError,
    SpanId, SpanKind, SpanStatus, ToolAttrs, Trace, TraceId, TraceStatus, make_content, now_micros,
    sanitize::sanitize_text,
};

/// Accumulates spans for the current trace. One recorder per session.
#[derive(Debug)]
pub struct TraceRecorder {
    current_trace: Option<Trace>,
    spans: Vec<Span>,
    active_spans: HashMap<String, SpanBuilder>,
}

impl Default for TraceRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl TraceRecorder {
    pub fn new() -> Self {
        Self {
            current_trace: None,
            spans: Vec::new(),
            active_spans: HashMap::new(),
        }
    }

    fn mint_id(&mut self) -> String {
        format!("span-{}", crate::new_id())
    }

    /// Start a new trace for a conversation turn.
    pub fn begin_trace(&mut self, session_id: Option<String>, title: Option<String>) -> TraceId {
        let id = format!("trace-{}", crate::new_id());
        let trace = Trace {
            id: id.clone(),
            session_id,
            title,
            tags: Vec::new(),
            started_at: now_micros(),
            finished_at: None,
            status: TraceStatus::Running,
        };
        self.current_trace = Some(trace.clone());
        self.spans.clear();
        self.active_spans.clear();
        id
    }

    /// The trace ID of the current trace, if any.
    pub fn current_trace_id(&self) -> Option<&str> {
        self.current_trace.as_ref().map(|t| t.id.as_str())
    }

    /// Record the start of an agent loop span (one per turn).
    pub fn begin_agent_span(&mut self, name: &str) -> Option<SpanId> {
        let trace_id = self.current_trace_id()?.to_owned();
        let id = self.mint_id();
        let builder = SpanBuilder {
            id: id.clone(),
            trace_id,
            parent_id: None,
            kind: SpanKind::Agent,
            name: name.to_owned(),
            started_at: now_micros(),
            input: None,
            events: Vec::new(),
        };
        self.active_spans.insert(id.clone(), builder);
        Some(id)
    }

    /// The runtime already aggregated all model calls in this turn.
    pub fn record_turn_usage(&mut self, span_id: &str, usage: &crate::usage::TurnUsage) {
        if let Some(builder) = self.active_spans.get_mut(span_id)
            && builder.kind == SpanKind::Agent
        {
            usage.record(&mut builder.events);
        }
    }

    /// Finish the agent span with the given status.
    pub fn finish_agent_span(&mut self, span_id: &str, status: SpanStatus) {
        if let Some(builder) = self.active_spans.remove(span_id) {
            self.spans.push(builder.finish(status, None));
        }
    }

    /// Finish the agent span, attaching the turn's failure evidence.
    /// `message` is sanitized here before storage, like tool evidence.
    pub fn finish_agent_span_with_error(
        &mut self,
        span_id: &str,
        kind: &str,
        message: &str,
        code: Option<&str>,
    ) {
        if let Some(builder) = self.active_spans.remove(span_id) {
            let error = SpanError::from_evidence(
                kind,
                sanitize_text(message),
                &ErrorEvidence {
                    message: Some(message),
                    code,
                    exit_code: None,
                    recoverable: None,
                },
            );
            self.spans.push(builder.finish_with_error(error));
        }
    }

    /// Record the start of a model generation span.
    pub fn begin_generation_span(
        &mut self,
        parent_id: Option<&str>,
        provider: &str,
        model: &str,
    ) -> Option<SpanId> {
        let trace_id = self.current_trace_id()?.to_owned();
        let id = self.mint_id();
        let builder = SpanBuilder {
            id: id.clone(),
            trace_id,
            parent_id: parent_id.map(str::to_owned),
            kind: SpanKind::Generation(GenerationAttrs {
                provider: provider.to_owned(),
                model_name: model.to_owned(),
                input_tokens: None,
                output_tokens: None,
                cache_read_tokens: None,
                cache_write_tokens: None,
                cost: None,
                finish_reason: None,
            }),
            name: format!("generation:{model}"),
            started_at: now_micros(),
            input: None,
            events: Vec::new(),
        };
        self.active_spans.insert(id.clone(), builder);
        Some(id)
    }

    /// Finish a generation span with usage data.
    pub fn finish_generation_span(
        &mut self,
        span_id: &str,
        input_tokens: Option<i64>,
        output_tokens: Option<i64>,
        cost: Option<f64>,
    ) {
        if let Some(mut builder) = self.active_spans.remove(span_id) {
            if let SpanKind::Generation(ref mut attrs) = builder.kind {
                attrs.input_tokens = input_tokens;
                attrs.output_tokens = output_tokens;
                attrs.cost = cost;
            }
            self.spans.push(builder.finish(SpanStatus::Ok, None));
        }
    }

    /// Record the start of a tool call span.
    pub fn begin_tool_span(
        &mut self,
        parent_id: Option<&str>,
        call_id: &str,
        tool: &str,
        input: Option<&serde_json::Value>,
    ) -> Option<SpanId> {
        let trace_id = self.current_trace_id()?.to_owned();
        let id = self.mint_id();
        let builder = SpanBuilder {
            id: id.clone(),
            trace_id,
            parent_id: parent_id.map(str::to_owned),
            kind: SpanKind::Tool(ToolAttrs {
                tool_name: tool.to_owned(),
                exit_code: None,
                is_error: false,
            }),
            name: format!("tool:{tool}"),
            started_at: now_micros(),
            input: input.map(|v| make_content(v.clone())),
            events: Vec::new(),
        };
        let key = format!("call:{call_id}");
        if let Some(previous) = self.active_spans.remove(&key) {
            // A re-announced call id must not silently drop the first span.
            self.spans.push(previous.finish_with_error(SpanError {
                kind: "duplicate-call".into(),
                message: "重复的工具调用 id，先前的调用被关闭".into(),
                category: ErrorCategory::ExecutionFailure,
                recovery_action: RecoveryAction::None,
            }));
        }
        self.active_spans.insert(key, builder);
        Some(id)
    }

    /// Finish a tool span by call ID.
    pub fn finish_tool_span(
        &mut self,
        call_id: &str,
        exit_code: Option<i32>,
        is_error: bool,
        output: Option<&serde_json::Value>,
    ) {
        self.finish_tool_span_with_evidence(call_id, exit_code, is_error, output, None, None);
    }

    /// Finish a tool span, classifying the failure from whatever evidence the
    /// caller observed (error text, machine code, exit code).
    ///
    /// `message` and `code` come from the runtime/tool result and are run
    /// through the sanitizer before they are stored — error text is exactly
    /// where a command line with a token tends to end up.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_tool_span_with_evidence(
        &mut self,
        call_id: &str,
        exit_code: Option<i32>,
        is_error: bool,
        output: Option<&serde_json::Value>,
        message: Option<&str>,
        code: Option<&str>,
    ) {
        let key = format!("call:{call_id}");
        if let Some(mut builder) = self.active_spans.remove(&key) {
            if let SpanKind::Tool(ref mut attrs) = builder.kind {
                attrs.exit_code = exit_code;
                attrs.is_error = is_error;
            }
            let status = if is_error {
                SpanStatus::Error
            } else {
                SpanStatus::Ok
            };
            let span = if is_error {
                // Failure diagnostics only retain a redacted tail. Never archive
                // the original command arguments or a raw JSON result envelope.
                builder.input = None;
                let span_output = output
                    .and_then(serde_json::Value::as_str)
                    .map(sanitize_text)
                    .map(|text| {
                        let start = text.char_indices().rev().nth(2047).map_or(0, |(i, _)| i);
                        let tail = if start > 0 {
                            format!("…{}", &text[start..])
                        } else {
                            text
                        };
                        make_content(serde_json::Value::String(tail))
                    });
                let clean_message = message
                    .filter(|m| !m.trim().is_empty())
                    .map(|text| sanitize_text(text).chars().take(300).collect())
                    .unwrap_or_else(|| {
                        exit_code.map_or_else(
                            || "工具未返回错误详情".into(),
                            |exit| format!("工具执行失败（退出码 {exit}）"),
                        )
                    });
                let error = SpanError::from_evidence(
                    "tool-error",
                    clean_message,
                    &ErrorEvidence {
                        message,
                        code,
                        exit_code,
                        recoverable: None,
                    },
                );
                builder.finish_with_error_and_output(error, span_output)
            } else {
                builder.finish(status, output.map(|v| make_content(v.clone())))
            };
            self.spans.push(span);
        }
    }

    /// Finish the current trace.
    pub fn finish_trace(&mut self, status: TraceStatus) -> Option<Trace> {
        self.close_active(status);
        let trace = self.current_trace.as_mut()?;
        trace.status = status;
        trace.finished_at = Some(now_micros());
        Some(trace.clone())
    }

    fn close_active(&mut self, status: TraceStatus) {
        for (_, builder) in self.active_spans.drain() {
            let span = if status == TraceStatus::Cancelled {
                builder.finish(SpanStatus::Unset, None)
            } else {
                builder.finish_with_error(SpanError {
                    kind: "trace-ended".into(),
                    message: "trace finished while span was still active".into(),
                    category: ErrorCategory::ExecutionFailure,
                    recovery_action: RecoveryAction::None,
                })
            };
            self.spans.push(span);
        }
    }

    /// Take the completed trace and its spans, clearing the recorder.
    pub fn take_completed(&mut self) -> Option<(Trace, Vec<Span>)> {
        let mut trace = self.current_trace.take()?;
        trace.finished_at.get_or_insert_with(now_micros);
        self.close_active(trace.status);
        let spans = std::mem::take(&mut self.spans);
        Some((trace, spans))
    }

    /// Read-only view of accumulated spans (for diagnostics).
    pub fn pending_spans(&self) -> &[Span] {
        &self.spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begin_and_finish_trace() {
        let mut recorder = TraceRecorder::new();
        let trace_id = recorder.begin_trace(Some("session-1".into()), Some("test".into()));
        assert!(!trace_id.is_empty());
        assert_eq!(recorder.current_trace_id(), Some(trace_id.as_str()));

        let trace = recorder.finish_trace(TraceStatus::Completed).unwrap();
        assert_eq!(trace.status, TraceStatus::Completed);
        assert!(trace.finished_at.is_some());
    }

    #[test]
    fn agent_span_lifecycle() {
        let mut recorder = TraceRecorder::new();
        recorder.begin_trace(Some("s".into()), None);
        let span_id = recorder.begin_agent_span("turn-1").unwrap();
        recorder.finish_agent_span(&span_id, SpanStatus::Ok);

        let (_trace, spans) = recorder.take_completed().unwrap();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].name, "turn-1");
        assert!(matches!(spans[0].kind, SpanKind::Agent));
    }

    #[test]
    fn tool_span_by_call_id() {
        let mut recorder = TraceRecorder::new();
        recorder.begin_trace(Some("s".into()), None);
        let agent = recorder.begin_agent_span("turn-1").unwrap();
        recorder.begin_tool_span(
            Some(&agent),
            "call-1",
            "bash",
            Some(&serde_json::json!({"command": "ls"})),
        );
        recorder.finish_tool_span("call-1", Some(0), false, None);
        recorder.finish_agent_span(&agent, SpanStatus::Ok);

        let (_, spans) = recorder.take_completed().unwrap();
        assert_eq!(spans.len(), 2);
        let tool_span = spans.iter().find(|s| s.name == "tool:bash").unwrap();
        assert!(matches!(tool_span.kind, SpanKind::Tool(_)));
        assert_eq!(tool_span.parent_id.as_deref(), Some(agent.as_str()));
    }

    #[test]
    fn unfinished_spans_are_closed_on_trace_finish() {
        let mut recorder = TraceRecorder::new();
        recorder.begin_trace(None, None);
        recorder.begin_agent_span("turn-1");
        // Deliberately not finishing the agent span.
        let (_, spans) = recorder.take_completed().unwrap();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].status, SpanStatus::Error);
        assert!(spans[0].error.is_some());
    }
}
