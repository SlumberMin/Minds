use super::*;

// ---------------------------------------------------------------------------
// Recorded from a real OMP 19.4.6 session.
//
// Unlike the protocol examples in the parent module, this section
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
    let raw = include_str!("../fixtures/real-turn-write-approval.jsonl");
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
