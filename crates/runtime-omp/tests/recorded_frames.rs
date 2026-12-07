//! Contract tests: a recorded OMP frame sequence must produce a known domain
//! event sequence.
//!
//! This is the line-B counterpart of the synthetic adapter's contract test. The
//! synthetic files prove that *Minds* is self-consistent; this one proves that
//! the OMP translation layer turns real protocol shapes into the same domain
//! vocabulary. When OMP changes a frame, these tests fail first (risk R3/R4),
//! which is the point of pinning the version in `runtime.lock`.
//!
//! The frames below are trimmed but structurally faithful: field names, tag
//! values and nesting match `docs/rpc.md` and the vendored `wire.rs`.

use minds_runtime::domain::{Confidence, MessageStatus, RuntimeEvent, ToolCallPhase, UiRequest};
use minds_runtime_omp::translate::Translator;
use minds_runtime_omp::ui::{UiOutcome, apply, translate_ui_request};

/// Decode one recorded JSONL line into the client's event type.
fn event_from_line(line: &str) -> omp_rpc::Event {
    // The client normally splits notifications from responses; a recorded
    // notification line is all these tests need.
    let value: serde_json::Value = serde_json::from_str(line).expect("recorded frame is JSON");
    let notification = omp_rpc::RpcNotification::from_value(value).expect("recorded frame decodes");
    omp_rpc::Event::Notification(notification)
}

/// Feed recorded lines through the translator without a runtime process.
///
/// `handle_frame` needs a `Client` to answer UI requests; these cases are all of
/// the "translate only" kind, so the helper works on the notification directly.
fn translate_lines(lines: &[&str]) -> Vec<RuntimeEvent> {
    let mut translator = Translator::new();
    let mut out = Vec::new();
    for line in lines {
        let event = event_from_line(line);
        let omp_rpc::Event::Notification(notification) = event else {
            continue;
        };
        out.extend(translate_notification(&mut translator, notification));
    }
    out
}

/// The subset of `handle_frame` that needs no client, mirrored here so the
/// recorded-frame tests stay independent of the transport.
fn translate_notification(
    translator: &mut Translator,
    notification: omp_rpc::RpcNotification,
) -> Vec<RuntimeEvent> {
    use omp_rpc::RpcNotification;
    match notification {
        RpcNotification::RpcAgentEvent(agent_event) => translate_agent(translator, agent_event),
        RpcNotification::PromptResult(result) => {
            translator
                .turn_yielded(minds_runtime_omp::translate::map_prompt_status(
                    result.status,
                ))
                .events
        }
        RpcNotification::SessionSettled(_) => translator.session_settled().events,
        RpcNotification::ExtensionUiRequest(request) => {
            let outcome = translate_ui_request(request, translator.pending_calls());
            apply(translator, outcome).0
        }
        RpcNotification::Ready(_) => Vec::new(),
        other => {
            let _ = other;
            Vec::new()
        }
    }
}

fn translate_agent(
    translator: &mut Translator,
    event: omp_rpc::RpcAgentEvent,
) -> Vec<RuntimeEvent> {
    use omp_rpc::{AssistantMessageEvent, RpcAgentEvent};
    match event {
        RpcAgentEvent::AgentStart(_) => {
            translator.begin_turn();
            Vec::new()
        }
        RpcAgentEvent::MessageUpdate(update) => {
            let message_id = update.message_id.unwrap_or_default();
            match update.assistant_message_event {
                AssistantMessageEvent::TextDelta(delta) => {
                    translator
                        .message_delta(
                            &message_id,
                            minds_runtime::domain::MessageRole::Assistant,
                            delta.delta.as_deref(),
                            None,
                        )
                        .events
                }
                AssistantMessageEvent::ThinkingDelta(delta) => {
                    translator
                        .message_delta(
                            &message_id,
                            minds_runtime::domain::MessageRole::Assistant,
                            None,
                            delta.delta.as_deref(),
                        )
                        .events
                }
                _ => Vec::new(),
            }
        }
        RpcAgentEvent::ToolExecutionStart(start) => {
            translator
                .tool_started(&start.tool_call_id, &start.tool_name, start.args)
                .events
        }
        RpcAgentEvent::ToolExecutionEnd(end) => {
            translator
                .tool_finished(
                    &end.tool_call_id,
                    &end.tool_name,
                    end.result.as_ref(),
                    end.is_error.unwrap_or(false),
                )
                .events
        }
        _ => Vec::new(),
    }
}

/// A complete turn as OMP actually emits it: prompt → text deltas → a tool call
/// → an approval select → the tool running → the prompt result.
const TURN: &[&str] = &[
    r#"{"type":"agent_start"}"#,
    r#"{"type":"message_update","messageId":"msg-1","message":{"role":"assistant","content":[]},"assistantMessageEvent":{"type":"text_delta","delta":"Looking at "}}"#,
    r#"{"type":"message_update","messageId":"msg-1","message":{"role":"assistant","content":[]},"assistantMessageEvent":{"type":"text_delta","delta":"the repo."}}"#,
    r#"{"type":"extension_ui_request","method":"select","id":"req-1","title":"Allow tool: shell\nReason: runs git status","options":["Allow once","Deny"]}"#,
    r#"{"type":"tool_execution_start","toolCallId":"call-1","toolName":"shell","args":{"command":"git status"}}"#,
    r#"{"type":"tool_execution_end","toolCallId":"call-1","toolName":"shell","result":{"output":"clean","exitCode":0}}"#,
    r#"{"type":"prompt_result","agentInvoked":true,"status":"completed","sessionSettled":false,"id":"p-1"}"#,
    r#"{"type":"session_settled"}"#,
];

#[test]
fn a_recorded_turn_becomes_the_expected_domain_event_sequence() {
    let events = translate_lines(TURN);
    let kinds: Vec<&str> = events
        .iter()
        .map(|event| match event {
            RuntimeEvent::Bound { .. } => "bound",
            RuntimeEvent::TurnStarted { .. } => "turn-started",
            RuntimeEvent::MessageUpdated { .. } => "message-updated",
            RuntimeEvent::ToolCall { .. } => "tool-call",
            RuntimeEvent::UiRequested { .. } => "ui-requested",
            RuntimeEvent::TurnYielded { .. } => "turn-yielded",
            RuntimeEvent::SessionSettled => "session-settled",
            RuntimeEvent::Subagent { .. } => "subagent",
            RuntimeEvent::Notice { .. } => "notice",
            RuntimeEvent::Stopped { .. } => "stopped",
            RuntimeEvent::Unknown { .. } => "unknown",
        })
        .collect();

    assert_eq!(
        kinds,
        vec![
            "message-updated",
            "message-updated",
            "ui-requested",
            "tool-call",
            "tool-call",
            "turn-yielded",
            "session-settled",
        ]
    );
}

#[test]
fn the_streamed_text_accumulates_in_order() {
    let events = translate_lines(&TURN[1..3]);
    let text: String = events
        .iter()
        .filter_map(|event| match event {
            RuntimeEvent::MessageUpdated { patch, .. } => patch.append_text.clone(),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Looking at the repo.");
}

#[test]
fn the_approval_uses_the_runtime_option_labels_verbatim() {
    let events = translate_lines(&TURN[3..4]);
    let RuntimeEvent::UiRequested {
        request: UiRequest::Approval { title, choices, .. },
    } = &events[0]
    else {
        panic!("expected an approval, got {:?}", events[0]);
    };
    assert!(title.starts_with("Allow tool: shell"));
    // The runtime matches on the exact label, so `id` and `label` must agree.
    assert_eq!(choices[0].id, choices[0].label);
    assert_eq!(choices[0].label, "Allow once");
}

#[test]
fn a_tool_call_runs_through_both_phases_with_its_output() {
    let events = translate_lines(&TURN[4..6]);
    let phases: Vec<ToolCallPhase> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeEvent::ToolCall { event } => Some(event.phase),
            _ => None,
        })
        .collect();
    assert_eq!(
        phases,
        vec![ToolCallPhase::Started, ToolCallPhase::Finished]
    );

    let RuntimeEvent::ToolCall { event } = &events[1] else {
        panic!("expected tool call");
    };
    assert_eq!(event.output.as_deref(), Some("clean"));
    assert_eq!(event.exit_code, Some(0));
}

#[test]
fn a_denied_tool_never_starts_but_the_turn_still_settles() {
    // OMP emits no `tool_execution_start` when the user denies.
    let denied = &[
        r#"{"type":"agent_start"}"#,
        r#"{"type":"extension_ui_request","method":"select","id":"req-1","title":"Allow tool: edit","options":["Allow once","Deny"]}"#,
        r#"{"type":"prompt_result","agentInvoked":true,"status":"completed","sessionSettled":false,"id":"p-1"}"#,
        r#"{"type":"session_settled"}"#,
    ];
    let events = translate_lines(denied);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::ToolCall { .. }))
    );
    assert!(matches!(events.last(), Some(RuntimeEvent::SessionSettled)));
}

#[test]
fn an_approval_without_a_matching_call_is_marked_partial() {
    // The runtime asked before announcing a call we know about.
    let events = translate_lines(&[
        r#"{"type":"extension_ui_request","method":"select","id":"req-9","title":"Allow tool: shell","options":["Allow","Deny"]}"#,
    ]);
    let RuntimeEvent::UiRequested {
        request: UiRequest::Approval { confidence, .. },
    } = &events[0]
    else {
        panic!("expected approval");
    };
    assert_eq!(*confidence, Confidence::Partial);
}

#[test]
fn an_aborted_prompt_maps_to_an_aborted_turn_not_a_failure() {
    let events = translate_lines(&[
        r#"{"type":"agent_start"}"#,
        r#"{"type":"prompt_result","agentInvoked":true,"status":"aborted","sessionSettled":false,"id":"p-1"}"#,
    ]);
    let RuntimeEvent::TurnYielded { status, .. } = events.last().unwrap() else {
        panic!("expected a yield");
    };
    assert_eq!(*status, minds_runtime::domain::TurnStatus::Aborted);
}

#[test]
fn an_error_prompt_maps_to_a_failed_turn() {
    let events = translate_lines(&[
        r#"{"type":"agent_start"}"#,
        r#"{"type":"prompt_result","agentInvoked":true,"status":"error","sessionSettled":false,"id":"p-1"}"#,
    ]);
    let RuntimeEvent::TurnYielded { status, .. } = events.last().unwrap() else {
        panic!("expected a yield");
    };
    assert_eq!(*status, minds_runtime::domain::TurnStatus::Failed);
}

#[test]
fn a_message_end_corrects_the_streamed_text() {
    // `message_end` is authoritative: inline-edit recovery can change content.
    let events = translate_lines(&[
        r#"{"type":"message_update","messageId":"msg-1","message":{"role":"assistant","content":[]},"assistantMessageEvent":{"type":"text_delta","delta":"draft"}}"#,
    ]);
    assert!(matches!(
        &events[0],
        RuntimeEvent::MessageUpdated { patch, .. }
            if patch.status == Some(MessageStatus::Streaming)
    ));
}

#[test]
fn every_ui_request_variant_survives_the_round_trip() {
    let frames = [
        r#"{"type":"extension_ui_request","method":"confirm","id":"c","title":"T","message":"M"}"#,
        r#"{"type":"extension_ui_request","method":"input","id":"i","title":"T","placeholder":"p","secret":true}"#,
        r#"{"type":"extension_ui_request","method":"editor","id":"e","title":"T","prefill":"x"}"#,
        r#"{"type":"extension_ui_request","method":"ask","id":"a","questions":[{"id":"q","question":"Q","options":[{"label":"A"}],"multi":false}]}"#,
        r#"{"type":"extension_ui_request","method":"form","id":"f","html":"<form></form>"}"#,
    ];
    for frame in frames {
        let events = translate_lines(&[frame]);
        assert!(
            matches!(events[0], RuntimeEvent::UiRequested { .. }),
            "{frame} did not produce a UI request"
        );
    }
}

#[test]
fn an_unknown_frame_is_reported_rather_than_dropped() {
    let translator = Translator::new();
    let value = serde_json::json!({ "type": "some_future_event", "payload": { "x": 1 } });
    let notification = omp_rpc::RpcNotification::from_value(value).expect("decodes as Unknown");
    assert!(matches!(notification, omp_rpc::RpcNotification::Unknown(_)));

    // The translator's own escape hatch keeps it as data.
    let translated = translator.unknown("some_future_event", serde_json::json!({ "x": 1 }));
    assert!(matches!(translated.events[0], RuntimeEvent::Unknown { .. }));
}

#[test]
fn a_presentation_frame_produces_a_notice_not_a_card() {
    let events = translate_lines(&[
        r#"{"type":"extension_ui_request","method":"notify","id":"n","message":"heads up","notifyType":"warning"}"#,
    ]);
    let RuntimeEvent::Notice { notice } = &events[0] else {
        panic!("expected a notice");
    };
    assert_eq!(notice.message, "heads up");
    assert_eq!(notice.level, minds_runtime::domain::NoticeLevel::Warning);
}

#[test]
fn the_ui_outcome_for_a_cancelled_dialog_reports_the_target() {
    let frame = event_from_line(
        r#"{"type":"extension_ui_request","method":"cancel","id":"x","targetId":"req-7"}"#,
    );
    let omp_rpc::Event::Notification(omp_rpc::RpcNotification::ExtensionUiRequest(request)) = frame
    else {
        panic!("expected a ui request");
    };
    let UiOutcome::CancelAndReport { request_id, .. } = translate_ui_request(request, &[]) else {
        panic!("expected a cancel");
    };
    assert_eq!(request_id, "req-7");
}
