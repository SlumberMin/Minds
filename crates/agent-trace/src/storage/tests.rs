use super::*;
use crate::*;

fn sample_trace() -> Trace {
    Trace {
        id: "trace-1".into(),
        session_id: Some("session-1".into()),
        title: Some("test".into()),
        tags: vec!["test".into()],
        started_at: 1000,
        finished_at: None,
        status: TraceStatus::Running,
    }
}

fn sample_span() -> Span {
    Span {
        id: "span-1".into(),
        trace_id: "trace-1".into(),
        parent_id: None,
        kind: SpanKind::Agent,
        name: "agent-loop".into(),
        status: SpanStatus::Ok,
        started_at: 1000,
        finished_at: Some(2000),
        input: Some(make_content(serde_json::json!({"prompt": "hello"}))),
        output: Some(make_content(serde_json::json!({"text": "world"}))),
        events: vec![],
        error: None,
        error_category: None,
        recovery_action: None,
    }
}

#[test]
fn migration_creates_all_tables() {
    let conn = open_in_memory().expect("opens");
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .expect("prepares")
        .query_map([], |row| row.get(0))
        .expect("queries")
        .filter_map(Result::ok)
        .collect();
    assert!(tables.contains(&"traces".to_string()));
    assert!(tables.contains(&"spans".to_string()));
    assert!(tables.contains(&"span_content".to_string()));
    assert!(tables.contains(&"schema_version".to_string()));
}

#[test]
fn insert_and_load_trace() {
    let conn = open_in_memory().expect("opens");
    let trace = sample_trace();
    insert_trace(&conn, &trace).expect("inserts");

    let loaded = load_trace(&conn, "trace-1").expect("loads");
    assert!(loaded.is_some());
    let loaded = loaded.unwrap();
    assert_eq!(loaded.id, "trace-1");
    assert_eq!(loaded.session_id, Some("session-1".into()));
    assert_eq!(loaded.status, TraceStatus::Running);
}

#[test]
fn finish_trace_updates_status() {
    let conn = open_in_memory().expect("opens");
    insert_trace(&conn, &sample_trace()).expect("inserts");
    finish_trace(&conn, "trace-1", TraceStatus::Completed, 5000).expect("finishes");

    let loaded = load_trace(&conn, "trace-1").expect("loads").unwrap();
    assert_eq!(loaded.status, TraceStatus::Completed);
    assert_eq!(loaded.finished_at, Some(5000));
}

#[test]
fn insert_and_load_span() {
    let conn = open_in_memory().expect("opens");
    insert_trace(&conn, &sample_trace()).expect("inserts");
    insert_span(&conn, &sample_span()).expect("inserts");

    let spans = load_spans(&conn, "trace-1").expect("loads");
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].id, "span-1");
    assert_eq!(spans[0].name, "agent-loop");
    assert_eq!(spans[0].status, SpanStatus::Ok);
}

#[test]
fn list_traces_orders_newest_first() {
    let conn = open_in_memory().expect("opens");
    let mut t1 = sample_trace();
    t1.id = "trace-1".into();
    t1.started_at = 1000;
    let t2 = Trace {
        id: "trace-2".into(),
        session_id: Some("session-1".into()),
        title: Some("second".into()),
        tags: vec![],
        started_at: 2000,
        finished_at: None,
        status: TraceStatus::Running,
    };
    insert_trace(&conn, &t1).expect("inserts t1");
    insert_trace(&conn, &t2).expect("inserts t2");

    let traces = list_traces(&conn, Some("session-1"), 10).expect("lists");
    assert_eq!(traces.len(), 2);
    assert_eq!(traces[0].id, "trace-2");
    assert_eq!(traces[1].id, "trace-1");
}

#[test]
fn span_with_error_round_trips() {
    let conn = open_in_memory().expect("opens");
    insert_trace(&conn, &sample_trace()).expect("inserts");

    let span = Span {
        id: "span-err".into(),
        trace_id: "trace-1".into(),
        parent_id: None,
        kind: SpanKind::Tool(ToolAttrs {
            tool_name: "bash".into(),
            exit_code: Some(1),
            is_error: true,
        }),
        name: "tool-call".into(),
        status: SpanStatus::Error,
        started_at: 1000,
        finished_at: Some(2000),
        input: None,
        output: None,
        events: vec![],
        error: Some(SpanError {
            kind: "exit-code".into(),
            message: "exited with 1".into(),
            category: ErrorCategory::ExecutionFailure,
            recovery_action: RecoveryAction::None,
        }),
        error_category: Some(ErrorCategory::ExecutionFailure),
        recovery_action: Some(RecoveryAction::None),
    };
    insert_span(&conn, &span).expect("inserts");

    let loaded = load_spans(&conn, "trace-1").expect("loads");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].status, SpanStatus::Error);
    assert!(loaded[0].error.is_some());
    assert_eq!(loaded[0].error.as_ref().unwrap().kind, "exit-code");
}

#[test]
fn reliability_summary_aggregates() {
    let conn = open_in_memory().expect("opens");
    insert_trace(&conn, &sample_trace()).expect("inserts");

    let ok_tool = Span {
        id: "span-ok".into(),
        trace_id: "trace-1".into(),
        parent_id: None,
        kind: SpanKind::Tool(ToolAttrs {
            tool_name: "bash".into(),
            exit_code: Some(0),
            is_error: false,
        }),
        name: "tool:bash".into(),
        status: SpanStatus::Ok,
        started_at: 1000,
        finished_at: Some(2000),
        input: None,
        output: None,
        events: vec![],
        error: None,
        error_category: None,
        recovery_action: None,
    };
    let mut failed_tool = ok_tool.clone();
    failed_tool.id = "span-err2".into();
    failed_tool.status = SpanStatus::Error;
    failed_tool.error = Some(SpanError {
        kind: "tool-error".into(),
        message: "timed out".into(),
        category: ErrorCategory::Timeout,
        recovery_action: RecoveryAction::None,
    });
    failed_tool.error_category = Some(ErrorCategory::Timeout);
    failed_tool.recovery_action = Some(RecoveryAction::None);
    let generation = Span {
        id: "span-gen".into(),
        trace_id: "trace-1".into(),
        parent_id: None,
        kind: SpanKind::Generation(GenerationAttrs {
            provider: "openai".into(),
            model_name: "gpt-4".into(),
            input_tokens: Some(100),
            output_tokens: Some(40),
            cache_read_tokens: Some(25),
            cache_write_tokens: None,
            cost: None,
            finish_reason: None,
        }),
        name: "generation:gpt-4".into(),
        status: SpanStatus::Ok,
        started_at: 900,
        finished_at: Some(1900),
        input: None,
        output: None,
        events: vec![],
        error: None,
        error_category: None,
        recovery_action: None,
    };
    insert_span(&conn, &ok_tool).expect("ok span");
    insert_span(&conn, &failed_tool).expect("err span");
    insert_span(&conn, &generation).expect("gen span");

    let summary = reliability_summary(&conn).expect("summary");
    assert_eq!(summary.traces_total, 1);
    assert_eq!(summary.spans_total, 3);
    assert_eq!(summary.spans_error, 1);
    assert_eq!(summary.by_category, vec![("D".to_owned(), 1)]);
    assert_eq!(summary.tools.len(), 1);
    assert_eq!(summary.tools[0].tool_name, "bash");
    assert_eq!(summary.tools[0].calls, 2);
    assert_eq!(summary.tools[0].errors, 1);
    assert_eq!(summary.input_tokens, Some(100));
    assert_eq!(summary.output_tokens, Some(40));
    assert_eq!(summary.cache_read_tokens, Some(25));
}

#[test]
fn rollback_includes_trace_spans_and_large_content() {
    let mut conn = open_in_memory().unwrap();
    let mut span = sample_span();
    span.output = Some(make_content(serde_json::json!("x".repeat(5000))));
    assert!(insert_completed(&mut conn, &sample_trace(), &[span.clone(), span]).is_err());
    assert!(load_trace(&conn, "trace-1").unwrap().is_none());
    assert_eq!(count_spans(&conn, "trace-1").unwrap(), 0);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM span_content", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn turn_sample_wins_over_generations_and_missing_does_not_turn_into_zero() {
    use crate::usage::TurnUsage;
    let mut conn = open_in_memory().unwrap();
    let mut recorder = recorder::TraceRecorder::new();
    recorder.begin_trace(None, None);
    let agent = recorder.begin_agent_span("agent").unwrap();
    let generation = recorder
        .begin_generation_span(Some(&agent), "provider", "model")
        .unwrap();
    recorder.finish_generation_span(&generation, Some(100), Some(20), None);
    let report = TurnUsage {
        input_tokens: Some(100),
        output_tokens: Some(20),
        cache_read_tokens: Some(45),
        cache_write_tokens: Some(0),
        total_tokens: Some(165),
    };
    recorder.record_turn_usage(&agent, &report);
    recorder.record_turn_usage(&agent, &report);
    recorder.finish_agent_span(&agent, SpanStatus::Ok);
    recorder.finish_trace(TraceStatus::Completed);
    let (trace, spans) = recorder.take_completed().unwrap();
    insert_completed(&mut conn, &trace, &spans).unwrap();
    let spans = load_spans(&conn, &trace.id).unwrap();
    assert_eq!(usage::for_trace(&spans), Some(report));

    recorder.begin_trace(None, None);
    let tool = recorder
        .begin_tool_span(None, "call", "shell", None)
        .unwrap();
    recorder.finish_trace(TraceStatus::Cancelled);
    let (cancelled, spans) = recorder.take_completed().unwrap();
    assert_eq!(spans[0].id, tool);
    assert_eq!(spans[0].status, SpanStatus::Unset);
    insert_completed(&mut conn, &cancelled, &spans).unwrap();
    let summary = reliability_summary(&conn).unwrap();
    assert_eq!(summary.traces_total, 2);
    assert_eq!(summary.traces_completed, 1);
    assert_eq!(summary.traces_cancelled, 1);
    assert_eq!(summary.traces_failed, 0);
    assert_eq!(summary.traces_with_usage, 1);
    assert_eq!(summary.input_tokens, Some(100));
    assert_eq!(summary.output_tokens, Some(20));
    assert_eq!(summary.cache_read_tokens, Some(45));
    assert_eq!(summary.cache_write_tokens, Some(0));
    assert_eq!(summary.total_tokens, Some(165));
    assert_eq!(summary.spans_error, 0);
}

#[test]
fn malformed_or_unmeasured_legacy_spans_do_not_report_free_turns() {
    let conn = open_in_memory().unwrap();
    insert_trace(&conn, &sample_trace()).unwrap();
    insert_span(&conn, &sample_span()).unwrap();
    for sql in [
        "UPDATE spans SET events='[]'",
        "UPDATE spans SET kind='generation', attributes='broken'",
        "UPDATE spans SET attributes='{\"kind\":\"generation\",\"provider\":\"a\",\"modelName\":\"b\",\"inputTokens\":-1}'",
    ] {
        conn.execute(sql, []).unwrap();
        let summary = reliability_summary(&conn).unwrap();
        assert_eq!(summary.traces_with_usage, 0);
        assert_eq!(summary.input_tokens, None);
        assert_eq!(summary.total_tokens, None);
    }
}
