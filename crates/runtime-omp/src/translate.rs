//! Translation from OMP wire frames to Minds domain events.
//!
//! This is the whole reason `crates/runtime-omp` is the only crate allowed to
//! mention OMP: everything here maps a protocol-specific shape onto the
//! runtime-agnostic model, so the UI never sees `extension_ui_request`,
//! `prompt_result`, or a `toolcall_delta`.
//!
//! The translator is stateful in exactly one way: it remembers announced tool
//! calls so an approval can be associated with the call it belongs to
//! (`approval.rs`). Everything else is a pure frame-to-events mapping, which
//! makes it testable without a running runtime.

use std::collections::BTreeMap;

use serde_json::Value;

use minds_runtime::domain::{
    MessagePatch, MessageRole, MessageStatus, Notice, NoticeLevel, RuntimeEvent, StopReason,
    ToolCallEvent, ToolCallId, ToolCallPhase, TurnId, TurnStatus, UiRequest, UsageCost,
    UsageReport,
};

use crate::approval::{self, PendingToolCall, SelectFrame};

/// One frame's worth of domain events, plus any approval bookkeeping.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Translated {
    pub events: Vec<RuntimeEvent>,
}

/// Stateful frame translator.
#[derive(Debug, Default)]
pub struct Translator {
    /// Tool calls announced by the assistant but not yet started.
    pending: Vec<PendingToolCall>,
    /// Turn currently running, if any.
    turn: Option<TurnId>,
    next_turn: u64,
    /// Tools already started, so a late "start" is not re-announced.
    started: Vec<ToolCallId>,
    /// Usage of the most recent `turn_end`, reported on the next yield.
    ///
    /// OMP puts usage on the turn's message, not on `prompt_result`, so it has
    /// to be carried across frames before the yield can report it.
    last_usage: Option<UsageReport>,
    /// Calls that announced themselves and may still be awaiting an approval.
    ///
    /// OMP starts the tool *before* it asks (verified on a real `write` turn:
    /// `tool_execution_start` precedes the approval `select`), so removing a
    /// call from `pending` on start would make every real approval `Partial`.
    /// The list is cleared when the tool actually finishes.
    awaiting_approval: Vec<PendingToolCall>,
    /// Announcement counter giving every pending call its stable order.
    next_seq: u64,
}

impl Translator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin a turn. OMP has no turn ids in its frames, so Minds mints them.
    pub fn begin_turn(&mut self) -> TurnId {
        self.next_turn += 1;
        let turn: TurnId = format!("turn-{}", self.next_turn);
        self.turn = Some(turn.clone());
        turn
    }

    /// A tool call was announced in an assistant message (not yet executing).
    ///
    /// Idempotent: a runtime may re-announce the same call (a restarted
    /// streaming message replays its blocks), and a duplicate entry would let
    /// one approval bind to the wrong call.
    pub fn announce_tool_call(&mut self, call_id: ToolCallId, tool: String, input: Option<Value>) {
        let known = self.started.contains(&call_id)
            || self.pending.iter().any(|call| call.call_id == call_id)
            || self
                .awaiting_approval
                .iter()
                .any(|call| call.call_id == call_id);
        if known {
            return;
        }
        self.next_seq += 1;
        let seq = self.next_seq;
        self.pending.push(PendingToolCall {
            call_id,
            tool,
            input,
            seq,
        });
    }

    /// Classify a `select` request, promoting it to an approval when it matches.
    ///
    /// When the approval binds to a known call, the tool is first reported as
    /// `RequiresAction` so the UI can show it as waiting (not running) while
    /// the card is pending; the request itself follows as `UiRequested`.
    /// Unbound approvals (partial confidence) emit no phase event — there is
    /// no call to attach the wait to.
    pub fn select(&mut self, frame: &SelectFrame) -> Translated {
        // Both lists: OMP starts the tool before asking for approval.
        let pending = self.pending_calls();
        let classified = approval::classify_select(frame, &pending);
        let mut events = Vec::new();
        if let Some(bound) = classified
            .approval
            .as_ref()
            .and_then(|evidence| evidence.call_id.clone())
            .and_then(|call_id| {
                pending
                    .iter()
                    .find(|call| call.call_id == call_id)
                    .map(|call| (call_id, call.tool.clone()))
            })
        {
            // Consume the binding: this approval now owns the call, so a
            // later approval for a parallel same-name tool binds the next one
            // instead of re-binding this call.
            self.awaiting_approval.retain(|c| c.call_id != bound.0);
            self.pending.retain(|c| c.call_id != bound.0);
            events.extend(self.tool_requires_action(&bound.0, &bound.1).events);
        }
        events.push(RuntimeEvent::UiRequested {
            request: classified.request,
        });
        Translated { events }
    }

    /// A call paused awaiting approval/input, reported before its request.
    pub fn tool_requires_action(&self, call_id: &str, tool: &str) -> Translated {
        Translated {
            events: vec![RuntimeEvent::ToolCall {
                event: ToolCallEvent {
                    call_id: call_id.to_owned(),
                    phase: ToolCallPhase::RequiresAction,
                    tool: tool.to_owned(),
                    input: None,
                    output: None,
                    exit_code: None,
                    error: None,
                },
            }],
        }
    }

    /// Any other UI request, forwarded with its structured shape preserved.
    pub fn ui_request(&self, request: UiRequest) -> Translated {
        Translated {
            events: vec![RuntimeEvent::UiRequested { request }],
        }
    }

    /// The assistant's streamed text or reasoning for one message.
    pub fn message_delta(
        &self,
        message_id: &str,
        role: MessageRole,
        text: Option<&str>,
        reasoning: Option<&str>,
    ) -> Translated {
        let patch = MessagePatch {
            append_text: text.map(str::to_owned),
            append_reasoning: reasoning.map(str::to_owned),
            status: Some(MessageStatus::Streaming),
            ..MessagePatch::default()
        };
        Translated {
            events: vec![RuntimeEvent::MessageUpdated {
                message_id: message_id.to_owned(),
                role,
                patch,
            }],
        }
    }

    /// A message finished. `message_end` is authoritative, so the patch replaces
    /// the body rather than appending, which corrects any drift from deltas.
    pub fn message_complete(&self, message_id: &str, role: MessageRole, text: &str) -> Translated {
        Translated {
            events: vec![RuntimeEvent::MessageUpdated {
                message_id: message_id.to_owned(),
                role,
                patch: MessagePatch {
                    replace_text: Some(text.to_owned()),
                    status: Some(MessageStatus::Complete),
                    ..MessagePatch::default()
                },
            }],
        }
    }

    /// A tool actually began executing. Announces it to the UI and stops
    /// treating the call as pending, so a later approval cannot bind to it.
    pub fn tool_started(&mut self, call_id: &str, tool: &str, args: Option<Value>) -> Translated {
        // Keep the call eligible for an approval that has not arrived yet, and
        // replace its arguments: the announced ones are a streaming partial
        // (`{"path": ""}` was observed on a real turn), while the start frame
        // carries the complete, parsed arguments.
        if let Some(index) = self.pending.iter().position(|call| call.call_id == call_id) {
            let mut call = self.pending.remove(index);
            if args.is_some() {
                call.input = args.clone();
            }
            self.awaiting_approval.push(call);
        }
        self.started.push(call_id.to_owned());
        Translated {
            events: vec![RuntimeEvent::ToolCall {
                event: ToolCallEvent {
                    call_id: call_id.to_owned(),
                    phase: ToolCallPhase::Started,
                    tool: tool.to_owned(),
                    input: args,
                    output: None,
                    exit_code: None,
                    error: None,
                },
            }],
        }
    }

    /// A tool's streamed output.
    pub fn tool_updated(&self, call_id: &str, tool: &str, chunk: &str) -> Translated {
        Translated {
            events: vec![RuntimeEvent::ToolCall {
                event: ToolCallEvent {
                    call_id: call_id.to_owned(),
                    phase: ToolCallPhase::Updated,
                    tool: tool.to_owned(),
                    input: None,
                    output: Some(chunk.to_owned()),
                    exit_code: None,
                    error: None,
                },
            }],
        }
    }

    /// A tool finished. `result` is opaque JSON; its text is extracted when the
    /// shape is one we understand, and summarised otherwise.
    pub fn tool_finished(
        &mut self,
        call_id: &str,
        tool: &str,
        result: Option<&Value>,
        is_error: bool,
    ) -> Translated {
        self.started.retain(|id| id != call_id);
        self.awaiting_approval
            .retain(|call| call.call_id != call_id);
        // A denied approval never starts the tool, so its finish (if any)
        // must also clear the not-yet-started list or the stale call would
        // bind the next approval as an Exact match.
        self.pending.retain(|call| call.call_id != call_id);
        let (output, exit_code) = summarise_tool_result(result);
        Translated {
            events: vec![RuntimeEvent::ToolCall {
                event: ToolCallEvent {
                    call_id: call_id.to_owned(),
                    phase: ToolCallPhase::Finished,
                    tool: tool.to_owned(),
                    input: None,
                    output,
                    exit_code,
                    error: is_error.then(|| "工具执行失败".to_string()),
                },
            }],
        }
    }

    /// The runtime yielded a turn. The status is mapped, never guessed.
    pub fn turn_yielded(&mut self, status: TurnStatus) -> Translated {
        let usage = self.last_usage.take();
        // Mint an id WITHOUT storing it: begin_turn would leave self.turn set
        // and a second yield would reuse the same phantom turn.
        let turn = match self.turn.take() {
            Some(turn) => turn,
            None => {
                self.next_turn += 1;
                format!("turn-{}", self.next_turn)
            }
        };
        Translated {
            events: vec![RuntimeEvent::TurnYielded {
                turn_id: turn,
                status,
                usage,
            }],
        }
    }

    pub fn session_settled(&self) -> Translated {
        Translated {
            events: vec![RuntimeEvent::SessionSettled],
        }
    }

    pub fn notice(&self, level: NoticeLevel, message: &str, code: Option<String>) -> Translated {
        Translated {
            events: vec![RuntimeEvent::Notice {
                notice: Notice {
                    level,
                    message: message.to_owned(),
                    code,
                },
            }],
        }
    }

    pub fn stopped(&self, reason: StopReason) -> Translated {
        Translated {
            events: vec![RuntimeEvent::Stopped { reason }],
        }
    }

    /// A frame this adapter does not model. Kept as data so the UI can show a
    /// diagnostic and keep going; the raw payload never reaches a component.
    pub fn unknown(&self, wire_type: &str, payload: Value) -> Translated {
        Translated {
            events: vec![RuntimeEvent::Unknown {
                wire_type: wire_type.to_owned(),
                payload,
            }],
        }
    }

    /// Record the usage a `turn_end` reported, for the next yield.
    ///
    /// OMP puts usage on the turn's final message rather than on
    /// `prompt_result`, so it has to be carried across frames.
    pub fn record_usage(&mut self, usage: Option<UsageReport>) {
        // One prompt can carry several turn_end usages (tool loops); summing
        // keeps the yield honest instead of reporting only the last segment.
        if let Some(usage) = usage {
            self.last_usage = Some(match self.last_usage.take() {
                Some(prev) => UsageReport {
                    input_tokens: prev.input_tokens + usage.input_tokens,
                    output_tokens: prev.output_tokens + usage.output_tokens,
                    cache_read_tokens: prev.cache_read_tokens + usage.cache_read_tokens,
                    cache_write_tokens: prev.cache_write_tokens + usage.cache_write_tokens,
                    total_tokens: prev.total_tokens + usage.total_tokens,
                    cost: minds_runtime::domain::UsageCost {
                        input: prev.cost.input + usage.cost.input,
                        output: prev.cost.output + usage.cost.output,
                        cache_read: prev.cost.cache_read + usage.cost.cache_read,
                        cache_write: prev.cost.cache_write + usage.cost.cache_write,
                        total: prev.cost.total + usage.cost.total,
                    },
                },
                None => usage,
            });
        }
    }

    /// Calls an approval may bind to: announced but not yet finished.
    ///
    /// Returns both announced-but-not-started calls and started-but-not-finished
    /// ones, because OMP asks for approval after starting the tool. The order is
    /// announcement order, which is what "earliest matching call" means.
    pub fn pending_calls(&self) -> Vec<PendingToolCall> {
        let mut all = self.awaiting_approval.clone();
        all.extend(self.pending.iter().cloned());
        all.sort_by_key(|call| call.seq);
        all
    }
}

/// Extract displayable text and an exit code from a tool result, tolerating
/// every shape OMP uses. Unknown shapes are stringified rather than dropped, so
/// the user can still see what the tool returned.
fn summarise_tool_result(result: Option<&Value>) -> (Option<String>, Option<i32>) {
    let Some(result) = result else {
        return (None, None);
    };
    match result {
        Value::String(text) => (Some(text.clone()), None),
        Value::Object(map) => {
            let exit_code = map
                .get("exitCode")
                .or_else(|| map.get("exit_code"))
                .and_then(Value::as_i64)
                .and_then(|code| i32::try_from(code).ok());
            let text = map
                .get("output")
                .or_else(|| map.get("stdout"))
                .or_else(|| map.get("content"))
                .or_else(|| map.get("text"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| {
                    if map.is_empty() {
                        None
                    } else {
                        // Structured result we do not model: show it as JSON
                        // rather than pretending the tool produced nothing.
                        serde_json::to_string_pretty(result).ok()
                    }
                });
            (text, exit_code)
        }
        Value::Null => (None, None),
        other => (Some(other.to_string()), None),
    }
}

/// Convert the wire's optional counters into a report, or `None` when the
/// runtime measured nothing (a failed turn may carry no usage at all).
pub fn usage_report(usage: Option<&omp_rpc::Usage>) -> Option<UsageReport> {
    let usage = usage?;
    let zero_if_absent = |value: Option<i64>| value.unwrap_or(0);
    let input = zero_if_absent(usage.input);
    let output = zero_if_absent(usage.output);
    let cache_read = zero_if_absent(usage.cache_read);
    let cache_write = zero_if_absent(usage.cache_write);

    // A usage frame with no counters carries no information; reporting zeros
    // would look like a free turn.
    if input == 0 && output == 0 && cache_read == 0 && cache_write == 0 {
        return None;
    }

    let cost = usage.cost.as_ref();
    let money = |value: Option<f64>| value.unwrap_or(0.0);
    Some(UsageReport {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_write_tokens: cache_write,
        total_tokens: usage
            .total_tokens
            .unwrap_or(input + output + cache_read + cache_write),
        cost: UsageCost {
            input: money(cost.and_then(|cost| cost.input)),
            output: money(cost.and_then(|cost| cost.output)),
            cache_read: money(cost.and_then(|cost| cost.cache_read)),
            cache_write: money(cost.and_then(|cost| cost.cache_write)),
            total: money(cost.and_then(|cost| cost.total)),
        },
    })
}

/// Map the typed `prompt_result` status onto a domain turn status.
///
/// The wire enum is closed, so there is nothing to guess: `Error` is the only
/// failure case and maps to `Failed` rather than being reported as success.
pub fn map_prompt_status(status: omp_rpc::PromptStatus) -> TurnStatus {
    match status {
        omp_rpc::PromptStatus::Completed => TurnStatus::Completed,
        omp_rpc::PromptStatus::Aborted => TurnStatus::Aborted,
        omp_rpc::PromptStatus::Error => TurnStatus::Failed,
    }
}

/// Map the typed notice level onto a domain level.
pub fn map_notify_type(level: omp_rpc::NotifyType) -> NoticeLevel {
    match level {
        omp_rpc::NotifyType::Error => NoticeLevel::Error,
        omp_rpc::NotifyType::Warning => NoticeLevel::Warning,
        _ => NoticeLevel::Info,
    }
}

/// Roles the domain model knows. Anything else is reported as `system` so an
/// unfamiliar role still reaches the transcript instead of disappearing.
pub fn map_role(role: Option<&str>) -> MessageRole {
    match role {
        Some("assistant") => MessageRole::Assistant,
        Some("user") => MessageRole::User,
        _ => MessageRole::System,
    }
}

/// A convenient view of the pending calls, for diagnostics and tests.
pub fn pending_by_tool(calls: &[PendingToolCall]) -> BTreeMap<&str, &ToolCallId> {
    calls
        .iter()
        .map(|call| (call.tool.as_str(), &call.call_id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn select_frame(title: &str) -> SelectFrame {
        SelectFrame {
            request_id: "req-1".into(),
            title: title.into(),
            options: vec!["Allow".into(), "Deny".into()],
            timeout_ms: None,
        }
    }

    #[test]
    fn text_delta_becomes_a_streaming_message_patch() {
        let translator = Translator::new();
        let translated =
            translator.message_delta("msg-1", MessageRole::Assistant, Some("hi"), None);
        let RuntimeEvent::MessageUpdated { patch, .. } = &translated.events[0] else {
            panic!("expected message update");
        };
        assert_eq!(patch.append_text.as_deref(), Some("hi"));
        assert_eq!(patch.status, Some(MessageStatus::Streaming));
    }

    #[test]
    fn completion_replaces_rather_than_appends() {
        let translator = Translator::new();
        let translated = translator.message_complete("msg-1", MessageRole::Assistant, "final");
        let RuntimeEvent::MessageUpdated { patch, .. } = &translated.events[0] else {
            panic!("expected message update");
        };
        assert_eq!(patch.replace_text.as_deref(), Some("final"));
        assert!(patch.append_text.is_none());
        assert_eq!(patch.status, Some(MessageStatus::Complete));
    }

    #[test]
    fn an_announced_call_is_associated_with_its_approval() {
        let mut translator = Translator::new();
        translator.announce_tool_call(
            "call-1".into(),
            "edit".into(),
            Some(json!({ "file_path": "/repo/a.rs" })),
        );
        let translated = translator.select(&select_frame("Allow tool: edit"));
        assert_eq!(phase(&translated), Some(ToolCallPhase::RequiresAction));
        let RuntimeEvent::UiRequested { request } = &translated.events[1] else {
            panic!("expected ui request");
        };
        let UiRequest::Approval {
            call_id,
            confidence,
            paths,
            ..
        } = request
        else {
            panic!("expected approval, got {request:?}");
        };
        assert_eq!(call_id.as_deref(), Some("call-1"));
        assert_eq!(*confidence, minds_runtime::domain::Confidence::Exact);
        assert_eq!(paths[0].path, "/repo/a.rs");
    }

    #[test]
    fn a_started_call_still_binds_to_a_late_approval() {
        // Verified against the real runtime: OMP emits `tool_execution_start`
        // *before* the approval `select`, because the tool is what asks. A call
        // dropped at start would make every real approval `Partial`.
        let mut translator = Translator::new();
        translator.announce_tool_call(
            "call-1".into(),
            "write".into(),
            Some(json!({ "path": "c.txt" })),
        );
        translator.tool_started("call-1", "write", None);

        let translated = translator.select(&select_frame("Allow tool: write"));
        // The bound call is reported as waiting first, then the request.
        assert_eq!(phase(&translated), Some(ToolCallPhase::RequiresAction));
        let RuntimeEvent::UiRequested {
            request:
                UiRequest::Approval {
                    confidence,
                    call_id,
                    ..
                },
        } = &translated.events[1]
        else {
            panic!("expected approval");
        };
        assert_eq!(*confidence, minds_runtime::domain::Confidence::Exact);
        assert_eq!(call_id.as_deref(), Some("call-1"));
    }

    #[test]
    fn a_finished_call_no_longer_binds_to_an_approval() {
        let mut translator = Translator::new();
        translator.announce_tool_call("call-1".into(), "shell".into(), Some(json!({})));
        translator.tool_started("call-1", "shell", None);
        translator.tool_finished("call-1", "shell", None, false);

        let translated = translator.select(&select_frame("Allow tool: shell"));
        let RuntimeEvent::UiRequested {
            request: UiRequest::Approval { confidence, .. },
        } = &translated.events[0]
        else {
            panic!("expected approval");
        };
        assert_eq!(*confidence, minds_runtime::domain::Confidence::Partial);
    }

    #[test]
    fn announcing_the_same_call_twice_does_not_duplicate_it() {
        let mut translator = Translator::new();
        translator.announce_tool_call("c".into(), "shell".into(), None);
        translator.announce_tool_call("c".into(), "shell".into(), None);
        assert_eq!(translator.pending_calls().len(), 1);
    }

    #[test]
    fn tool_start_and_update_and_finish_produce_three_phases() {
        let mut translator = Translator::new();
        let started = translator.tool_started("c1", "shell", Some(json!({ "command": "ls" })));
        let updated = translator.tool_updated("c1", "shell", "partial ");
        let finished =
            translator.tool_finished("c1", "shell", Some(&json!({ "output": "done" })), false);

        assert_eq!(phase(&started), Some(ToolCallPhase::Started));
        assert_eq!(phase(&updated), Some(ToolCallPhase::Updated));
        assert_eq!(phase(&finished), Some(ToolCallPhase::Finished));
    }

    fn phase(translated: &Translated) -> Option<ToolCallPhase> {
        match &translated.events[0] {
            RuntimeEvent::ToolCall { event } => Some(event.phase),
            _ => None,
        }
    }

    #[test]
    fn tool_result_text_is_extracted_from_the_common_shapes() {
        assert_eq!(
            summarise_tool_result(Some(&json!({ "output": "ok", "exitCode": 0 }))),
            (Some("ok".into()), Some(0))
        );
        assert_eq!(
            summarise_tool_result(Some(&json!("plain"))),
            (Some("plain".into()), None)
        );
        assert_eq!(summarise_tool_result(None), (None, None));
    }

    #[test]
    fn an_unmodelled_object_result_is_shown_as_json() {
        let (text, _) = summarise_tool_result(Some(&json!({ "custom": [1, 2] })));
        assert!(text.unwrap().contains("custom"));
    }

    #[test]
    fn failed_tools_carry_an_error_and_no_exit_code_when_unknown() {
        let mut translator = Translator::new();
        let translated = translator.tool_finished("c1", "shell", None, true);
        let RuntimeEvent::ToolCall { event } = &translated.events[0] else {
            panic!("expected tool call");
        };
        assert!(event.error.is_some());
        assert!(event.exit_code.is_none());
    }

    #[test]
    fn prompt_status_maps_without_guessing() {
        assert_eq!(
            map_prompt_status(omp_rpc::PromptStatus::Completed),
            TurnStatus::Completed
        );
        assert_eq!(
            map_prompt_status(omp_rpc::PromptStatus::Aborted),
            TurnStatus::Aborted
        );
        assert_eq!(
            map_prompt_status(omp_rpc::PromptStatus::Error),
            TurnStatus::Failed
        );
    }

    #[test]
    fn turn_ids_are_minted_and_monotonic() {
        let mut translator = Translator::new();
        let first = translator.begin_turn();
        let second = translator.begin_turn();
        assert_ne!(first, second);
        let yielded = translator.turn_yielded(TurnStatus::Completed);
        let RuntimeEvent::TurnYielded { turn_id, .. } = &yielded.events[0] else {
            panic!("expected yield");
        };
        assert_eq!(turn_id, &second);
    }

    #[test]
    fn yielding_without_a_turn_still_reports_a_turn_id() {
        let mut translator = Translator::new();
        let yielded = translator.turn_yielded(TurnStatus::Completed);
        let RuntimeEvent::TurnYielded { turn_id, .. } = &yielded.events[0] else {
            panic!("expected yield");
        };
        assert!(!turn_id.is_empty());
    }

    #[test]
    fn a_real_usage_frame_becomes_a_report() {
        // Shape captured from a real turn_end.
        let usage: omp_rpc::Usage = serde_json::from_value(json!({
            "input": 16577, "output": 56, "cacheRead": 0, "cacheWrite": 0,
            "totalTokens": 16633,
            "cost": { "input": 0.00497, "output": 0.0000672, "cacheRead": 0, "cacheWrite": 0, "total": 0.00504 }
        }))
        .expect("decodes");
        let report = usage_report(Some(&usage)).expect("a report");
        assert_eq!(report.input_tokens, 16577);
        assert_eq!(report.output_tokens, 56);
        assert_eq!(report.total_tokens, 16633);
        assert!((report.cost.total - 0.00504).abs() < 1e-9);
    }

    #[test]
    fn a_usage_frame_with_no_counters_reports_nothing() {
        // Reporting zeros would look like a free turn.
        let usage: omp_rpc::Usage = serde_json::from_value(json!({})).expect("decodes");
        assert!(usage_report(Some(&usage)).is_none());
        assert!(usage_report(None).is_none());
    }

    #[test]
    fn recorded_usage_is_reported_once_and_cleared() {
        let mut translator = Translator::new();
        translator.begin_turn();
        translator.record_usage(Some(UsageReport {
            input_tokens: 10,
            output_tokens: 2,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            total_tokens: 12,
            cost: UsageCost {
                input: 0.0,
                output: 0.0,
                cache_read: 0.0,
                cache_write: 0.0,
                total: 0.0,
            },
        }));
        let first = translator.turn_yielded(TurnStatus::Completed);
        let RuntimeEvent::TurnYielded { usage, .. } = &first.events[0] else {
            panic!("expected a yield");
        };
        assert_eq!(usage.as_ref().map(|u| u.total_tokens), Some(12));

        // The next turn must not inherit the previous turn's usage.
        translator.begin_turn();
        let second = translator.turn_yielded(TurnStatus::Completed);
        let RuntimeEvent::TurnYielded { usage, .. } = &second.events[0] else {
            panic!("expected a yield");
        };
        assert!(usage.is_none());
    }

    #[test]
    fn unknown_frames_are_kept_as_data() {
        let translator = Translator::new();
        let translated = translator.unknown("something_new", json!({ "a": 1 }));
        let RuntimeEvent::Unknown { wire_type, .. } = &translated.events[0] else {
            panic!("expected unknown");
        };
        assert_eq!(wire_type, "something_new");
    }

    #[test]
    fn unrecognised_roles_still_reach_the_transcript() {
        assert_eq!(map_role(Some("assistant")), MessageRole::Assistant);
        assert_eq!(map_role(Some("tool")), MessageRole::System);
        assert_eq!(map_role(None), MessageRole::System);
    }
}
