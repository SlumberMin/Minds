use super::*;
use minds_runtime::domain::UsageCost;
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
    let translated = translator.message_delta("msg-1", MessageRole::Assistant, Some("hi"), None);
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
fn multi_step_usage_is_summed_reported_once_and_cleared() {
    let mut translator = Translator::new();
    translator.begin_turn();
    let step = UsageReport {
        input_tokens: 10,
        output_tokens: 2,
        cache_read_tokens: Some(0),
        cache_write_tokens: 0,
        total_tokens: 12,
        cost: UsageCost {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.25,
        },
    };
    translator.record_usage(Some(step.clone()));
    translator.record_usage(Some(step));
    let first = translator.turn_yielded(TurnStatus::Completed);
    let RuntimeEvent::TurnYielded { usage, .. } = &first.events[0] else {
        panic!("expected a yield");
    };
    assert_eq!(usage.as_ref().map(|u| u.total_tokens), Some(24));
    assert_eq!(usage.as_ref().map(|u| u.cost.total), Some(0.5));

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

#[test]
fn restarted_translators_do_not_reuse_turn_ids() {
    assert_ne!(
        Translator::new().begin_turn(),
        Translator::new().begin_turn()
    );
}

#[test]
fn failed_tool_uses_stderr_nested_exit_and_content_blocks() {
    let mut translator = Translator::new();
    for (payload, detail, exit) in [
        (
            json!({"stdout":"started","stderr":"permission denied","details":{"exitCode":13}}),
            "permission denied",
            13,
        ),
        (
            json!({"content":[{"type":"text","text":"launching\npython: command not found"}],"exit_code":127}),
            "command not found",
            127,
        ),
    ] {
        let result = translator.tool_finished("c", "bash", Some(&payload), true);
        let RuntimeEvent::ToolCall { event } = &result.events[0] else {
            panic!()
        };
        assert_eq!(event.exit_code, Some(exit));
        assert!(event.error.as_deref().unwrap().contains(detail));
        assert!(!event.output.as_deref().unwrap().starts_with('{'));
    }
}
