use super::*;
use crate::domain::{MessagePatch, MessageRole, ToolCallEvent, ToolCallPhase, TurnStatus};
use serde_json::json;

fn call(tool: &str, args: serde_json::Value, error: Option<&str>) -> RuntimeEvent {
    RuntimeEvent::ToolCall {
        event: ToolCallEvent {
            call_id: format!("c-{tool}"),
            phase: ToolCallPhase::Finished,
            tool: tool.into(),
            input: Some(args),
            output: None,
            exit_code: None,
            error: error.map(str::to_owned),
        },
    }
}

fn yield_turn() -> RuntimeEvent {
    RuntimeEvent::TurnYielded {
        turn_id: "t".into(),
        status: TurnStatus::Completed,
        usage: None,
    }
}

fn user() -> RuntimeEvent {
    RuntimeEvent::MessageUpdated {
        message_id: "m".into(),
        role: MessageRole::User,
        patch: MessagePatch::default(),
    }
}

#[test]
fn four_identical_calls_report_a_loop() {
    let mut detector = StuckDetector::default();
    let mut seen = None;
    for index in 0..4 {
        seen = detector.observe(&call("shell", json!({ "command": "ls" }), None));
        if index < 3 {
            assert!(seen.is_none(), "should not report before the threshold");
        }
    }
    assert!(matches!(
        seen,
        Some(StuckPattern::IdenticalCall { ref tool, count: 4 }) if tool == "shell"
    ));
}

#[test]
fn argument_key_order_does_not_defeat_the_check() {
    let mut detector = StuckDetector::default();
    for _ in 0..3 {
        detector.observe(&call("shell", json!({ "a": 1, "b": 2 }), None));
    }
    let last = detector.observe(&call("shell", json!({ "b": 2, "a": 1 }), None));
    assert!(last.is_some(), "reordered keys are the same call");
}

#[test]
fn a_different_argument_resets_the_loop() {
    let mut detector = StuckDetector::default();
    detector.observe(&call("shell", json!({ "command": "ls" }), None));
    detector.observe(&call("shell", json!({ "command": "ls" }), None));
    detector.observe(&call("shell", json!({ "command": "pwd" }), None));
    let last = detector.observe(&call("shell", json!({ "command": "ls" }), None));
    assert!(last.is_none());
}

#[test]
fn three_similar_errors_report_a_loop() {
    let mut detector = StuckDetector::default();
    let mut seen = None;
    for index in 1..=3 {
        seen = detector.observe(&call(
            "shell",
            json!({ "command": "make" }),
            Some(&format!("build failed at line {index}")),
        ));
    }
    assert!(matches!(
        seen,
        Some(StuckPattern::ErrorLoop { ref tool, count: 3 }) if tool == "shell"
    ));
}

#[test]
fn different_errors_are_not_a_loop() {
    let mut detector = StuckDetector::default();
    detector.observe(&call("shell", json!({}), Some("not found")));
    detector.observe(&call("shell", json!({}), Some("permission denied")));
    let last = detector.observe(&call("shell", json!({}), Some("timeout")));
    assert!(last.is_none(), "different failures are progress");
}

#[test]
fn six_alternating_calls_report_a_ping_pong() {
    let mut detector = StuckDetector::default();
    let mut seen = None;
    for index in 0..6 {
        let event = if index % 2 == 0 {
            call("read", json!({ "path": "a" }), None)
        } else {
            call("write", json!({ "path": "a" }), None)
        };
        seen = detector.observe(&event);
    }
    assert!(matches!(seen, Some(StuckPattern::Alternation { .. })));
}

#[test]
fn repeated_identical_calls_are_not_reported_as_alternation() {
    // Three of A then three of B is not ABAB; the identical check owns AAAA.
    let mut detector = StuckDetector::default();
    for _ in 0..3 {
        detector.observe(&call("a", json!({}), None));
    }
    for _ in 0..3 {
        detector.observe(&call("b", json!({}), None));
    }
    assert!(!matches!(
        detector.detect(),
        Some(StuckPattern::Alternation { .. })
    ));
}

#[test]
fn consecutive_assistant_turns_report_a_monologue() {
    let mut detector = StuckDetector::default();
    let mut seen = None;
    for _ in 0..6 {
        seen = detector.observe(&yield_turn());
    }
    assert!(matches!(seen, Some(StuckPattern::Monologue { turns: 6 })));
}

#[test]
fn a_tool_call_breaks_the_monologue() {
    let mut detector = StuckDetector::default();
    for _ in 0..5 {
        detector.observe(&yield_turn());
    }
    detector.observe(&call("shell", json!({}), None));
    let next = detector.observe(&yield_turn());
    assert!(next.is_none());
}

#[test]
fn a_user_message_resets_the_monologue() {
    let mut detector = StuckDetector::default();
    for _ in 0..5 {
        detector.observe(&yield_turn());
    }
    detector.observe(&user());
    for _ in 0..5 {
        assert!(detector.observe(&yield_turn()).is_none());
    }
}

#[test]
fn repeated_compactions_report_a_loop() {
    let mut detector = StuckDetector::default();
    let mut seen = None;
    for _ in 0..3 {
        seen = detector.observe(&RuntimeEvent::Unknown {
            wire_type: "auto_compaction_start".into(),
            payload: serde_json::Value::Null,
        });
    }
    assert!(matches!(
        seen,
        Some(StuckPattern::CompactionLoop { count: 3 })
    ));
}

#[test]
fn the_same_pattern_is_reported_once() {
    let mut detector = StuckDetector::default();
    for _ in 0..4 {
        detector.observe(&call("shell", json!({ "c": 1 }), None));
    }
    // Continuing to repeat the call must not produce another notice.
    for _ in 0..4 {
        assert!(
            detector
                .observe(&call("shell", json!({ "c": 1 }), None))
                .is_none()
        );
    }
}

#[test]
fn every_pattern_has_an_actionable_message() {
    let patterns = [
        StuckPattern::IdenticalCall {
            tool: "shell".into(),
            count: 4,
        },
        StuckPattern::ErrorLoop {
            tool: "shell".into(),
            count: 3,
        },
        StuckPattern::Alternation {
            first: "a".into(),
            second: "b".into(),
        },
        StuckPattern::Monologue { turns: 6 },
        StuckPattern::CompactionLoop { count: 3 },
    ];
    for pattern in patterns {
        let message = pattern.message();
        assert!(message.chars().count() > 10, "{message}");
        assert!(
            !message.contains("error"),
            "no bare 'error' wording: {message}"
        );
        assert!(pattern.code().starts_with("stuck."));
    }
}

fn step(
    id: usize,
    phase: ToolCallPhase,
    input: Option<serde_json::Value>,
    output: Option<&str>,
) -> RuntimeEvent {
    RuntimeEvent::ToolCall {
        event: ToolCallEvent {
            call_id: id.to_string(),
            phase,
            tool: "read".into(),
            input,
            output: output.map(str::to_owned),
            error: None,
            exit_code: None,
        },
    }
}

#[test]
fn parallel_reads_across_files_and_ranges_are_progress() {
    let mut detector = StuckDetector::default();
    for range in [false, true] {
        for id in 0..64 {
            let input = if range {
                json!({"path": "same.txt", "offset": id * 100, "limit": 100})
            } else {
                json!({"path": format!("src/{id}.rs")})
            };
            assert_eq!(
                detector.observe(&step(id, ToolCallPhase::Started, Some(input), None)),
                None
            );
        }
        for id in (0..64).rev() {
            assert_eq!(
                detector.observe(&step(id, ToolCallPhase::Finished, None, Some("same"))),
                None
            );
        }
    }
}

#[test]
fn missing_arguments_or_changing_result_break_the_chain() {
    let mut detector = StuckDetector::default();
    for id in 0..10 {
        assert_eq!(
            detector.observe(&step(id, ToolCallPhase::Finished, None, Some("ok"))),
            None
        );
    }
    for id in 0..10 {
        detector.observe(&step(
            id,
            ToolCallPhase::Started,
            Some(json!({"path":"log"})),
            None,
        ));
        assert_eq!(
            detector.observe(&step(
                id,
                ToolCallPhase::Finished,
                None,
                Some(&id.to_string())
            )),
            None
        );
    }
}

#[test]
fn repeated_split_calls_warn_once_and_reset_across_user_turns() {
    let mut detector = StuckDetector::default();
    for _ in 0..2 {
        for id in 0..7 {
            detector.observe(&step(
                id,
                ToolCallPhase::Started,
                Some(json!({"path":"same"})),
                None,
            ));
            let warning = detector.observe(&step(id, ToolCallPhase::Finished, None, Some("same")));
            assert_eq!(warning.is_some(), id == 3);
        }
        assert_eq!(detector.observe(&user()), None);
    }
}

#[test]
fn different_targets_and_changing_results_do_not_form_error_or_alternation_loops() {
    let mut detector = StuckDetector::default();
    for id in 0..10 {
        assert_eq!(
            detector.observe(&call("read", json!({"path":id}), Some("failed"))),
            None
        );
    }
    for id in 0..10 {
        let event = step(
            id,
            ToolCallPhase::Finished,
            Some(json!({"path": id % 2})),
            Some(&id.to_string()),
        );
        assert_eq!(detector.observe(&event), None);
    }
}
