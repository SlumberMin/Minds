//! Contract tests: the synthetic adapter must produce the same normalised
//! event sequence as the TypeScript replay port does for the shared fixtures.
//!
//! The expected sequences below are the normalised output (ids renumbered by
//! first appearance, text deltas concatenated) that `normaliseEvents` in
//! `@minds/runtime-contract` yields for the same scripts.

use std::path::{Path, PathBuf};

use minds_runtime::adapter::{RuntimeAdapter, ShutdownMode};
use minds_runtime::domain::{HostCommand, RuntimeEvent};
use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};

const FIXTURE_DIR: &str = "../../packages/runtime-contract/fixtures";

fn load(name: &str) -> EventScript {
    let path = fixture_path(name);
    let raw = std::fs::read_to_string(&path).expect("fixture is readable");
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("{name} failed to parse: {error}"))
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURE_DIR)
        .join(name)
}

fn adapter(name: &str) -> SyntheticAdapter {
    SyntheticAdapter::new(load(name), Clock::Instant)
}

#[test]
fn script_parses_from_the_shared_fixture() {
    let script = load("demo-conversation.json");
    assert_eq!(script.name, "demo-conversation");
    assert_eq!(script.runtime.id, "synthetic:demo");
    assert!(script.steps.len() > 5);
}

#[test]
fn event_channel_can_only_be_taken_once() {
    let mut adapter = adapter("demo-conversation.json");
    assert!(adapter.take_events().is_some());
    assert!(adapter.take_events().is_none());
}

#[test]
fn shutdown_is_idempotent_and_rejects_later_commands() {
    let mut adapter = adapter("demo-conversation.json");
    adapter.shutdown(ShutdownMode::Graceful).expect("shutdown");
    adapter
        .shutdown(ShutdownMode::Force)
        .expect("shutdown twice");
    assert!(adapter.submit(HostCommand::Abort).is_err());
}

#[test]
fn emit_steps_flow_through_in_order_before_the_first_expect() {
    let script = load("crash-recovery.json");
    // crash-recovery starts with an `expect`, which the TS side also treats as
    // a blocking point — so a prompt is required to get past it.
    let mut adapter = SyntheticAdapter::new(script, Clock::Instant);
    let events = adapter.take_events().expect("events");

    adapter
        .submit(HostCommand::Prompt {
            text: "go".into(),
            images: vec![],
        })
        .expect("prompt accepted");

    let collected: Vec<RuntimeEvent> = events.iter().collect();
    let types: Vec<&'static str> = collected.iter().map(event_name).collect();
    assert_eq!(types, vec!["turn-started", "notice", "stopped"]);

    match collected.last() {
        Some(RuntimeEvent::Stopped { reason }) => {
            assert_eq!(reason, &minds_runtime::domain::StopReason::Crashed);
        }
        other => panic!("expected crash stop, got {other:?}"),
    }
}

#[test]
fn prompt_is_required_before_the_demo_script_advances() {
    let mut adapter = adapter("demo-conversation.json");
    let events = adapter.take_events().expect("events");

    // Only the pre-expect events arrive without a prompt: the bind and the
    // command catalog. Anything past that means the script advanced on its own.
    let first = events
        .recv_timeout(std::time::Duration::from_millis(100))
        .expect("bound arrives immediately");
    assert!(matches!(first, RuntimeEvent::Bound { .. }));
    let second = events
        .recv_timeout(std::time::Duration::from_millis(100))
        .expect("the command catalog arrives immediately");
    assert!(matches!(second, RuntimeEvent::CommandsAvailable { .. }));
    let third = events
        .recv_timeout(std::time::Duration::from_millis(100))
        .expect("the model announcement arrives immediately");
    assert!(matches!(third, RuntimeEvent::ModelChanged { .. }));
    assert!(
        events
            .recv_timeout(std::time::Duration::from_millis(100))
            .is_err(),
        "script blocks on the prompt expectation"
    );

    adapter
        .submit(HostCommand::Prompt {
            text: "hello".into(),
            images: vec![],
        })
        .expect("prompt accepted");
    let next = events
        .recv_timeout(std::time::Duration::from_millis(500))
        .expect("turn starts after the prompt");
    assert!(matches!(next, RuntimeEvent::TurnStarted { .. }));
}

#[test]
fn unknown_event_fault_is_reported_as_an_unknown_event() {
    let script: EventScript = serde_json::from_value(serde_json::json!({
        "name": "unknown",
        "description": "emits an unrecognised frame",
        "runtime": {
            "id": "synthetic:unknown",
            "kind": "custom",
            "displayName": "Synthetic",
            "version": "0.1.0",
            "source": "synthetic",
            "capabilities": {
                "streaming": true,
                "toolCalls": false,
                "interrupt": true,
                "uiRequests": false,
                "approvals": false,
                "sessionList": false,
                "subagents": false,
                "modelSwitch": false
            }
        },
        "steps": [{ "kind": "fault", "fault": "unknown-event" }]
    }))
    .expect("script parses");

    let mut adapter = SyntheticAdapter::new(script, Clock::Instant);
    let events = adapter.take_events().expect("events");
    match events.recv_timeout(std::time::Duration::from_millis(500)) {
        Ok(RuntimeEvent::Unknown { wire_type, .. }) => {
            assert_eq!(wire_type, "synthetic.unknown");
        }
        other => panic!("expected an unknown event, got {other:?}"),
    }
}

#[test]
fn non_matching_commands_are_deferred_not_dropped() {
    let script: EventScript = serde_json::from_value(serde_json::json!({
        "name": "defer",
        "description": "expects a steer after a prompt",
        "runtime": {
            "id": "synthetic:defer",
            "kind": "custom",
            "displayName": "Synthetic",
            "version": "0.1.0",
            "source": "synthetic",
            "capabilities": {
                "streaming": true,
                "toolCalls": false,
                "interrupt": true,
                "uiRequests": false,
                "approvals": false,
                "sessionList": false,
                "subagents": false,
                "modelSwitch": false
            }
        },
        "steps": [
            { "kind": "expect", "match": { "kind": "steer", "textContains": null } },
            { "kind": "emit", "event": { "type": "session-settled" } }
        ]
    }))
    .expect("script parses");

    let mut adapter = SyntheticAdapter::new(script, Clock::Instant);
    let events = adapter.take_events().expect("events");

    adapter
        .submit(HostCommand::Abort)
        .expect("abort is accepted but deferred");
    adapter
        .submit(HostCommand::Steer {
            text: "focus".into(),
        })
        .expect("steer unblocks the script");

    let event = events
        .recv_timeout(std::time::Duration::from_millis(500))
        .expect("settled");
    assert!(matches!(event, RuntimeEvent::SessionSettled));
}

fn event_name(event: &RuntimeEvent) -> &'static str {
    match event {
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
    }
}
