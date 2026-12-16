//! Translation from OMP wire frames to Minds domain events.
//!
//! This is the whole reason `crates/runtime-omp` is the only crate allowed to
//! mention OMP: everything here maps a protocol-specific shape onto the
//! runtime-agnostic model, so the UI never sees `extension_ui_request`,
//! `prompt_result`, or a `toolcall_delta`.
//!
//! The translator tracks the running turn, its accumulated usage and the
//! announced tool calls an approval can bind to.

mod fields;

pub(crate) use fields::add_usage;
use fields::summarise_tool_result;
pub use fields::{map_notify_type, map_prompt_status, map_role, usage_report};

use serde_json::Value;

use minds_runtime::domain::{
    MessagePatch, MessageRole, MessageStatus, Notice, NoticeLevel, RuntimeEvent, StopReason,
    ToolCallEvent, ToolCallId, ToolCallPhase, TurnId, TurnStatus, UiRequest, UsageReport,
};

use crate::approval::{self, PendingToolCall, SelectFrame};

fn display_text(role: MessageRole, text: &str) -> String {
    match role {
        MessageRole::User => minds_runtime::prompt::original(text).to_owned(),
        _ => text.to_owned(),
    }
}

/// One frame's worth of domain events, plus any approval bookkeeping.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Translated {
    pub events: Vec<RuntimeEvent>,
}

// The host can restart an adapter inside one live session. Reusing its turn
// ids would merge two timeline entries and suppress the second trace.
fn next_turn_id() -> TurnId {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("turn-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Stateful frame translator.
#[derive(Debug, Default)]
pub struct Translator {
    /// Tool calls announced by the assistant but not yet started.
    pending: Vec<PendingToolCall>,
    /// Turn currently running, if any.
    turn: Option<TurnId>,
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
    /// Error text already shown for the running turn (the assistant error
    /// frame and the terminal prompt result can describe the same failure).
    last_error_notice: Option<String>,
}

impl Translator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin a turn. OMP has no turn ids in its frames, so Minds mints them.
    pub fn begin_turn(&mut self) -> TurnId {
        let turn = next_turn_id();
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
            append_text: text.map(|text| display_text(role, text)),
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
                    replace_text: Some(display_text(role, text)),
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
        // Carry the tool's own first meaningful line into the failure so
        // the transcript and trace can tell failures apart; the recorder
        // sanitizes it before storage.
        let error = if is_error {
            let detail = output.as_deref().and_then(|text| {
                text.lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .map(|line| line.chars().take(200).collect::<String>())
            });
            Some(match detail {
                Some(text) => text,
                None => match exit_code {
                    Some(code) => format!("工具执行失败（退出码 {code}）"),
                    None => "工具执行失败".to_string(),
                },
            })
        } else {
            None
        };
        Translated {
            events: vec![RuntimeEvent::ToolCall {
                event: ToolCallEvent {
                    call_id: call_id.to_owned(),
                    phase: ToolCallPhase::Finished,
                    tool: tool.to_owned(),
                    input: None,
                    output,
                    exit_code,
                    error,
                },
            }],
        }
    }

    /// Remember an error already shown this turn (dedupe input for
    /// `prompt_error_events`).
    pub fn note_error_notice(&mut self, message: &str) {
        self.last_error_notice = Some(message.to_string());
    }

    /// The terminal prompt failure as a UI notice, once per turn. The
    /// assistant error frame may already have reported the same text, so
    /// repeat deliveries of the same message are suppressed.
    pub fn prompt_error_events(&mut self, result: &omp_rpc::PromptResultEvent) -> Translated {
        let Some(error) = &result.error else {
            return Translated { events: Vec::new() };
        };
        if self.last_error_notice.as_deref() == Some(error.message.as_str()) {
            return Translated { events: Vec::new() };
        }
        self.last_error_notice = Some(error.message.clone());
        let mut detail = error.message.trim().to_owned();
        if detail.is_empty() {
            detail = "模型服务返回错误".to_string();
        }
        if let Some(status) = error.http_status {
            detail.push_str(&format!("（HTTP {status}）"));
        }
        if error.retryable {
            detail.push_str("，可稍后重试");
        }
        self.notice(NoticeLevel::Error, &detail, Some("omp.prompt-error".into()))
    }

    /// The runtime yielded a turn. The status is mapped, never guessed.
    pub fn turn_yielded(&mut self, status: TurnStatus) -> Translated {
        self.last_error_notice = None;
        let usage = self.last_usage.take();
        // Mint an id WITHOUT storing it: begin_turn would leave self.turn set
        // and a second yield would reuse the same phantom turn.
        let turn = self.turn.take().unwrap_or_else(next_turn_id);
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
                Some(prev) => add_usage(prev, usage),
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

#[cfg(test)]
mod tests;
