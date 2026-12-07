//! Wire-contract tests against the shared fixture files.
//!
//! The TS package `@minds/runtime-contract` and this crate describe the same
//! domain model. The fixtures committed under
//! `packages/runtime-contract/fixtures/` are the shared source of truth: if a
//! rename, tag change or optionality drifts on either side, these tests fail.

use std::path::{Path, PathBuf};

use minds_runtime::domain::{RuntimeDescriptor, RuntimeEvent, UiRequest};
use serde_json::Value;

const FIXTURE_DIR: &str = "../../packages/runtime-contract/fixtures";

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURE_DIR)
        .canonicalize()
        .expect("fixture directory exists")
}

fn read_fixture(name: &str) -> Value {
    let path = fixture_dir().join(name);
    let raw = std::fs::read_to_string(&path).expect("fixture is readable");
    serde_json::from_str(&raw).expect("fixture is valid JSON")
}

fn script_steps(fixture: &Value) -> &Vec<Value> {
    fixture["steps"].as_array().expect("steps array")
}

#[test]
fn fixtures_parse_into_domain_events() {
    for name in ["demo-conversation.json", "crash-recovery.json"] {
        let fixture = read_fixture(name);
        let steps = script_steps(&fixture);
        assert!(!steps.is_empty(), "{name} has steps");

        for (index, step) in steps.iter().enumerate() {
            if step["kind"] == "emit" {
                let parsed: RuntimeEvent = serde_json::from_value(step["event"].clone())
                    .unwrap_or_else(|error| panic!("{name} step {index} failed: {error}"));
                // Round-trip: what Rust writes must be what TS wrote.
                let serialised = serde_json::to_value(&parsed).expect("serialisable");
                assert_eq!(serialised, step["event"], "{name} step {index} drifted");
            }
        }
    }
}

#[test]
fn demo_fixture_contains_the_expected_shape() {
    let fixture = read_fixture("demo-conversation.json");
    let events: Vec<RuntimeEvent> = script_steps(&fixture)
        .iter()
        .filter(|step| step["kind"] == "emit")
        .map(|step| serde_json::from_value(step["event"].clone()).expect("parses"))
        .collect();

    let event_types: Vec<_> = events.iter().map(event_name).collect();
    assert_eq!(
        event_types,
        vec![
            "bound",
            // The demo script carries the command catalog and the model: the
            // composer's slash menu and the header badge are built from them.
            "commands-available",
            "model-changed",
            "turn-started",
            "message-updated",
            "message-updated",
            "tool-call",
            "ui-requested",
            "tool-call",
            "message-updated",
            "turn-yielded",
            "session-settled",
        ]
    );

    let approval = events
        .iter()
        .find_map(|event| match event {
            RuntimeEvent::UiRequested {
                request: UiRequest::Approval { tool, choices, .. },
            } => Some((tool.clone(), choices.len())),
            _ => None,
        })
        .expect("demo contains one approval");
    assert_eq!(approval, ("shell".to_string(), 3));
}

#[test]
fn fixture_runtime_descriptors_parse() {
    for name in ["demo-conversation.json", "crash-recovery.json"] {
        let fixture = read_fixture(name);
        let descriptor: RuntimeDescriptor =
            serde_json::from_value(fixture["runtime"].clone()).expect("descriptor parses");
        assert!(descriptor.id.starts_with("synthetic:"));
    }
}

#[test]
fn host_commands_round_trip_between_languages() {
    // Shape written by the TypeScript side; parsed here, re-serialised and
    // compared. Guards the `kind` tags and camelCase field names.
    let commands = serde_json::json!([
        { "kind": "prompt", "text": "hi", "images": [] },
        { "kind": "steer", "text": "focus" },
        { "kind": "abort" },
        {
            "kind": "answer-ui",
            "answer": { "kind": "confirm", "requestId": "r1", "value": true }
        },
        { "kind": "switch-model", "provider": "anthropic", "modelId": "claude" }
    ]);

    for command in commands.as_array().expect("array") {
        let parsed: minds_runtime::domain::HostCommand =
            serde_json::from_value(command.clone()).expect("parses");
        let serialised = serde_json::to_value(&parsed).expect("serialisable");
        assert_eq!(&serialised, command);
    }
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
