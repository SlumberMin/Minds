use super::*;

#[test]
fn span_kind_tag_matches_serde_name() {
    assert_eq!(SpanKind::Agent.tag(), "agent");
    assert_eq!(
        SpanKind::Generation(GenerationAttrs {
            provider: "openai".into(),
            model_name: "gpt-4".into(),
            input_tokens: None,
            output_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cost: None,
            finish_reason: None,
        })
        .tag(),
        "generation"
    );
    assert_eq!(
        SpanKind::Approval(ApprovalAttrs {
            tool_name: "bash".into(),
            approved: true,
            wait_duration_us: 1_000_000,
        })
        .tag(),
        "approval"
    );
}

#[test]
fn small_content_is_inline() {
    let value = serde_json::json!({"text": "hello"});
    assert_eq!(classify_content(&value), ContentSource::Inline);
}

#[test]
fn large_content_is_a_reference() {
    let value = serde_json::json!({"text": "x".repeat(5000)});
    assert_eq!(classify_content(&value), ContentSource::Ref);
}

#[test]
fn span_builder_produces_a_finished_span() {
    let builder = SpanBuilder {
        id: "span-1".into(),
        trace_id: "trace-1".into(),
        parent_id: None,
        kind: SpanKind::Agent,
        name: "agent-loop".into(),
        started_at: 1000,
        input: None,
        events: Vec::new(),
    };
    let span = builder.finish(SpanStatus::Ok, None);
    assert_eq!(span.status, SpanStatus::Ok);
    assert!(span.finished_at.is_some());
    assert!(span.finished_at.unwrap() >= span.started_at);
}

#[test]
fn span_builder_error_sets_status() {
    let builder = SpanBuilder {
        id: "span-2".into(),
        trace_id: "trace-1".into(),
        parent_id: None,
        kind: SpanKind::Tool(ToolAttrs {
            tool_name: "bash".into(),
            exit_code: Some(1),
            is_error: true,
        }),
        name: "tool-call".into(),
        started_at: 2000,
        input: None,
        events: Vec::new(),
    };
    let span = builder.finish_with_error(SpanError {
        kind: "exit-code".into(),
        message: "exited with 1".into(),
        category: ErrorCategory::ExecutionFailure,
        recovery_action: RecoveryAction::None,
    });
    assert_eq!(span.status, SpanStatus::Error);
    assert!(span.error.is_some());
}

#[test]
fn trace_serialises_round_trip() {
    let trace = Trace {
        id: "trace-1".into(),
        session_id: Some("session-1".into()),
        title: Some("test turn".into()),
        tags: vec!["test".into()],
        started_at: 1000,
        finished_at: Some(2000),
        status: TraceStatus::Completed,
    };
    let json = serde_json::to_string(&trace).expect("serialises");
    let back: Trace = serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back.id, "trace-1");
    assert_eq!(back.status, TraceStatus::Completed);
}

#[test]
fn evaluator_has_a_distinct_discriminator_and_kind() {
    let kind = SpanKind::Evaluator(EvaluatorAttrs {
        kind: "tests".into(),
        score: Some(1.0),
    });
    let json = serde_json::to_value(&kind).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"kind":"evaluator","evaluatorKind":"tests","score":1.0})
    );
    assert_eq!(serde_json::from_value::<SpanKind>(json).unwrap(), kind);
}
