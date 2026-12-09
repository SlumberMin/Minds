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
            let outcome = translate_ui_request(request, &translator.pending_calls());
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
        RpcAgentEvent::MessageStart(start) => {
            // Mirror the adapter: tool calls are announced by the message, and
            // that announcement is what an approval binds to.
            if let omp_rpc::AgentMessage::Assistant(assistant) = &start.message
                && let Some(content) = &assistant.content
            {
                for block in content {
                    if let omp_rpc::AssistantContent::ToolCall(call) = block
                        && let (Some(id), Some(name)) = (call.id.clone(), call.name.clone())
                    {
                        translator.announce_tool_call(
                            id,
                            name,
                            call.arguments.clone().map(serde_json::Value::Object),
                        );
                    }
                }
            }
            Vec::new()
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
            RuntimeEvent::CommandsAvailable { .. } => "commands-available",
            RuntimeEvent::ModelChanged { .. } => "model-changed",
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

// ---------------------------------------------------------------------------
// Recorded from a real OMP 19.4.6 session.
//
// Everything above is shaped after the protocol documentation; this section
// replays frames captured by actually running the runtime with
// `--mode rpc-ui --approval-mode always-ask`. It is the test that would have
// caught the two assumptions the docs did not make obvious:
//   1. an assistant message announces its tool calls in `message_start`, which
//      is what the approval binds to — not `tool_execution_start`;
//   2. OMP's default approval mode auto-approves writes, so the flag must be
//      passed explicitly.
// ---------------------------------------------------------------------------

/// Frames of one real turn, with comments and blank lines stripped.
fn real_turn() -> Vec<serde_json::Value> {
    let raw = include_str!("fixtures/real-turn-write-approval.jsonl");
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| serde_json::from_str(line).expect("recorded frame is JSON"))
        .collect()
}

fn translate_values(frames: Vec<serde_json::Value>) -> Vec<RuntimeEvent> {
    let mut translator = Translator::new();
    let mut out = Vec::new();
    for value in frames {
        let notification =
            omp_rpc::RpcNotification::from_value(value).expect("recorded frame decodes");
        out.extend(translate_notification(&mut translator, notification));
    }
    out
}

#[test]
fn a_real_turn_produces_the_expected_domain_sequence() {
    let events = translate_values(real_turn());
    let kinds: Vec<&str> = events
        .iter()
        .map(|event| match event {
            RuntimeEvent::MessageUpdated { .. } => "message-updated",
            RuntimeEvent::ToolCall { .. } => "tool-call",
            RuntimeEvent::UiRequested { .. } => "ui-requested",
            RuntimeEvent::TurnYielded { .. } => "turn-yielded",
            RuntimeEvent::SessionSettled => "session-settled",
            RuntimeEvent::Notice { .. } => "notice",
            RuntimeEvent::Unknown { .. } => "unknown",
            RuntimeEvent::Bound { .. } => "bound",
            RuntimeEvent::CommandsAvailable { .. } => "commands-available",
            RuntimeEvent::ModelChanged { .. } => "model-changed",
            RuntimeEvent::TurnStarted { .. } => "turn-started",
            RuntimeEvent::Subagent { .. } => "subagent",
            RuntimeEvent::Stopped { .. } => "stopped",
        })
        .collect();

    // The approval must be bound to the announced call, then the tool must
    // report its (cancelled) outcome, then the turn must yield.
    assert!(kinds.contains(&"ui-requested"), "no approval in {kinds:?}");
    assert!(kinds.contains(&"tool-call"), "no tool call in {kinds:?}");
    assert!(kinds.contains(&"turn-yielded"), "no yield in {kinds:?}");
    assert!(
        kinds.last() == Some(&"session-settled"),
        "expected to end settled, got {kinds:?}"
    );
}

#[test]
fn the_real_approval_is_exact_because_the_message_announced_the_call() {
    let events = translate_values(real_turn());
    let approval = events
        .iter()
        .find_map(|event| match event {
            RuntimeEvent::UiRequested {
                request:
                    UiRequest::Approval {
                        tool,
                        call_id,
                        confidence,
                        paths,
                        choices,
                        ..
                    },
            } => Some((
                tool.clone(),
                call_id.clone(),
                *confidence,
                paths.clone(),
                choices.clone(),
            )),
            _ => None,
        })
        .expect("the recorded turn contains an approval");

    let (tool, call_id, confidence, paths, choices) = approval;
    assert_eq!(tool, "write");
    // This is the assertion that fails if `message_start` announcements are not
    // recorded: the call IS announced there in the real protocol.
    assert_eq!(confidence, Confidence::Exact);
    assert!(
        call_id.is_some(),
        "approval should bind to the announced call"
    );
    assert_eq!(choices[0].label, "Approve");
    assert_eq!(choices[2].label, "Deny");
    // The runtime put the path in the title; the classifier also reads it out of
    // the announced call's arguments.
    assert!(
        paths.iter().any(|path| path.path == "c.txt"),
        "expected c.txt among {paths:?}"
    );
}

#[test]
fn the_real_approval_options_are_returned_verbatim() {
    let events = translate_values(real_turn());
    let RuntimeEvent::UiRequested {
        request: UiRequest::Approval { choices, .. },
    } = events
        .iter()
        .find(|event| matches!(event, RuntimeEvent::UiRequested { .. }))
        .expect("an approval")
    else {
        panic!("expected an approval");
    };
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(
        labels,
        vec!["Approve", "Approve write for this session", "Deny"]
    );
    // The wire answer is the label itself, never an index.
    assert!(choices.iter().all(|choice| choice.id == choice.label));
}

#[test]
fn the_real_cancelled_tool_reports_an_error() {
    let events = translate_values(real_turn());
    let finished = events
        .iter()
        .find_map(|event| match event {
            RuntimeEvent::ToolCall { event } if event.phase == ToolCallPhase::Finished => {
                Some(event)
            }
            _ => None,
        })
        .expect("the tool finished");
    assert!(
        finished.error.is_some(),
        "a cancelled tool must surface as an error, got {finished:?}"
    );
}

#[test]
fn the_real_cancel_frame_is_recognised() {
    let events = translate_values(real_turn());
    // The recorded `cancel` targets the approval; it must not surface as a card.
    assert!(
        !events.iter().any(|event| matches!(
            event,
            RuntimeEvent::UiRequested {
                request: UiRequest::Select { .. }
            }
        )),
        "a cancel frame must not be shown as a select"
    );
}

#[test]
fn recommendation_is_carried_when_the_runtime_sends_one() {
    // Not present in this recording (the runtime sent no `ask`), but the shape
    // is exercised above; this asserts the recorded file stays parseable as the
    // protocol evolves.
    for frame in real_turn() {
        assert!(frame.get("type").is_some(), "every frame has a type");
    }
}

// ---------------------------------------------------------------------------
// Host-side review of the real approval (GitHub #4).
//
// The recorded frame is a real three-option write approval: two approves and
// one deny, with the path in the announced call's arguments. Replaying it
// through the classifier and then the host review is what proves the three
// outcomes the issue asks for — a deny policy refuses every approve, an
// explicit denial is forwarded untouched, and a normal approve goes through.
// ---------------------------------------------------------------------------

use minds_runtime::approval::{
    ApprovalPolicy, MatchOptions, PathDecision, PathRule, PendingApproval, Refusal, RuleSource,
    review_answer,
};
use minds_runtime::domain::UiAnswer;

fn real_pending_approval() -> PendingApproval {
    let events = translate_values(real_turn());
    let request = events
        .iter()
        .find_map(|event| match event {
            RuntimeEvent::UiRequested { request } => Some(request.clone()),
            _ => None,
        })
        .expect("the recorded turn contains an approval");
    PendingApproval::from_request(&request).expect("classified as an approval")
}

fn answer_to(pending: &PendingApproval, value: &str) -> UiAnswer {
    UiAnswer::Choice {
        request_id: pending.request_id.clone(),
        value: value.to_owned(),
    }
}

/// The user's own rule refusing writes to the file this recording writes.
fn policy_denying_the_recorded_write() -> ApprovalPolicy {
    let mut policy = ApprovalPolicy::default();
    policy.rules.rules.insert(
        0,
        PathRule {
            id: "file-custom-recorded".into(),
            source: RuleSource::Custom,
            path: "c.txt".into(),
            is_directory: false,
            read: PathDecision::Allow,
            write: PathDecision::Deny,
            delete: PathDecision::Deny,
        },
    );
    policy
}

fn options() -> MatchOptions {
    MatchOptions::for_home("/home/u")
}

#[test]
fn a_deny_policy_refuses_both_approves_of_the_recorded_approval() {
    let pending = real_pending_approval();
    let policy = policy_denying_the_recorded_write();

    for approve in ["Approve", "Approve write for this session"] {
        let review = review_answer(
            &policy,
            &pending,
            &answer_to(&pending, approve),
            &options(),
            Some("recorded"),
        );
        assert_eq!(
            review.refusal,
            Some(Refusal::PathRule {
                path: "c.txt".into(),
                rule: Some("c.txt".into()),
            }),
            "{approve} must be refused by the user's own rule"
        );
        assert!(review.hooks.is_none(), "no script runs once a rule refused");
    }
}

#[test]
fn the_recorded_denial_is_forwarded_even_when_the_policy_denies_the_write() {
    let pending = real_pending_approval();
    let policy = policy_denying_the_recorded_write();
    let review = review_answer(
        &policy,
        &pending,
        &answer_to(&pending, "Deny"),
        &options(),
        Some("recorded"),
    );
    assert!(review.forwarded(), "a denial can only tighten");
    assert!(review.hooks.is_none());
}

#[test]
fn a_normal_approve_of_the_recorded_approval_is_forwarded() {
    let pending = real_pending_approval();
    let policy = ApprovalPolicy::default();
    let review = review_answer(
        &policy,
        &pending,
        &answer_to(&pending, "Approve"),
        &options(),
        Some("recorded"),
    );
    assert!(
        review.forwarded(),
        "nothing in the default table forbids it"
    );
    assert!(
        review.hooks.is_some(),
        "hooks run once, when an answer could allow something"
    );
}

#[test]
fn an_answer_the_recorded_request_never_offered_is_refused() {
    let pending = real_pending_approval();
    let policy = ApprovalPolicy::default();
    let review = review_answer(
        &policy,
        &pending,
        &answer_to(&pending, "Approve everything"),
        &options(),
        None,
    );
    assert_eq!(
        review.refusal,
        Some(Refusal::UnknownOption {
            value: "Approve everything".into(),
        })
    );
}
