use super::*;
use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
use serde_json::json;

fn make_native_tool(id: &str, function: &str) -> ToolManifest {
    ToolManifest {
        id: id.into(),
        name: id.into(),
        description: "test".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({"type": "object"}),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: function.into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations::default(),
        execution: ExecutionPolicy::default(),
    }
}

#[test]
fn register_and_execute() {
    let mut executor = NativeExecutor::new();
    executor.register("echo", |args, _ctx| {
        let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("empty");
        Ok(ToolResult::text(text, 0))
    });

    let tool = make_native_tool("echo", "echo");
    let ctx = ExecutionContext::new("test-session".into());
    let result = executor
        .execute(&tool, json!({"text": "hello"}), &ctx)
        .unwrap();

    assert!(result.is_success());
    assert_eq!(result.text_content(), Some("hello"));
}

#[test]
fn unregistered_function_returns_not_found() {
    let executor = NativeExecutor::new();
    let tool = make_native_tool("missing", "nonexistent");
    let ctx = ExecutionContext::new("test".into());

    let err = executor.execute(&tool, json!({}), &ctx).unwrap_err();
    assert!(matches!(err, ToolError::NotFound(_)));
}

#[test]
fn cancellation_before_execution() {
    let mut executor = NativeExecutor::new();
    executor.register("slow", |_args, _ctx| Ok(ToolResult::text("done", 1000)));

    let tool = make_native_tool("slow", "slow");
    let ctx = ExecutionContext::new("test".into());
    ctx.cancel.cancel();

    let result = executor.execute(&tool, json!({}), &ctx).unwrap();
    assert_eq!(result.status, crate::result::ToolStatus::Cancelled);
}

#[test]
fn a_slow_native_function_times_out() {
    let mut executor = NativeExecutor::new();
    executor.register("slow", |_args, _ctx| {
        std::thread::sleep(Duration::from_secs(5));
        Ok(ToolResult::text("late", 0))
    });
    let tool = make_native_tool("slow", "slow");
    let ctx = ExecutionContext::new("t".into()).with_timeout(Duration::from_millis(100));
    let start = Instant::now();
    let result = executor.execute(&tool, json!({}), &ctx).unwrap();
    assert_eq!(result.status, crate::result::ToolStatus::TimedOut);
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(ctx.cancel.is_cancelled());
}

#[test]
fn cancellation_token_is_shared() {
    let token = CancellationToken::new();
    let clone = token.clone();

    assert!(!token.is_cancelled());
    clone.cancel();
    assert!(token.is_cancelled());
}

#[test]
fn trace_recorder_records_tool_span() {
    use minds_agent_trace::{SpanKind, TraceStatus};

    let mut executor = NativeExecutor::new();
    executor.register("echo", |args, _ctx| {
        let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("empty");
        Ok(ToolResult::text(text, 0))
    });

    let recorder = Arc::new(Mutex::new(TraceRecorder::new()));
    {
        let mut rec = recorder.lock().unwrap();
        rec.begin_trace(Some("test-session".into()), Some("test trace".into()));
    }

    let tool = make_native_tool("echo", "echo");
    let ctx =
        ExecutionContext::new("test-session".into()).with_trace_recorder(Arc::clone(&recorder));

    let result = executor
        .execute(&tool, json!({"text": "hello"}), &ctx)
        .unwrap();
    assert!(result.is_success());

    // Finish trace and check spans
    let (trace, spans) = {
        let mut rec = recorder.lock().unwrap();
        rec.finish_trace(TraceStatus::Completed);
        rec.take_completed().unwrap()
    };

    assert_eq!(trace.status, TraceStatus::Completed);
    // Should have one tool span
    let tool_spans: Vec<_> = spans
        .iter()
        .filter(|s| matches!(s.kind, SpanKind::Tool(_)))
        .collect();
    assert_eq!(tool_spans.len(), 1);
    assert_eq!(tool_spans[0].name, "tool:echo");
}

#[test]
fn workspace_confinement_allows_inside_and_rejects_escape() {
    let workspace = std::path::PathBuf::from("/repo");
    let ctx = ExecutionContext::new("s".into()).with_workspace(workspace);
    assert!(resolve_workspace_path(&ctx, "src/main.rs").is_ok());
    assert!(resolve_workspace_path(&ctx, "/repo/src/main.rs").is_ok());
    assert!(resolve_workspace_path(&ctx, "../secret.txt").is_err());
    assert!(resolve_workspace_path(&ctx, "/etc/passwd").is_err());
    assert!(resolve_workspace_path(&ctx, "src/../../etc/passwd").is_err());
    // No workspace (manual calls): legacy behaviour passes through.
    let manual = ExecutionContext::new("m".into());
    assert!(resolve_workspace_path(&manual, "/etc/passwd").is_ok());
}
