//! End-to-end integration tests for MTS.
//!
//! Verifies the full flow: tool definition → registration → execution →
//! trace recording → audit persistence.

use std::sync::{Arc, Mutex};

use minds_agent_trace::recorder::TraceRecorder;
use serde_json::json;

use minds_tool_system::audit::AuditLog;
use minds_tool_system::executor::{ExecutionContext, NativeExecutor, ToolExecutor};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::permission::{PolicyMode, ToolPermissionManager};
use minds_tool_system::registry::ToolRegistry;
use minds_tool_system::result::ToolResult;

fn make_echo_tool() -> ToolManifest {
    ToolManifest {
        id: "echo".into(),
        name: "echo".into(),
        description: "Echoes back the input text".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({
            "type": "object",
            "properties": {
                "text": { "type": "string" }
            },
            "required": ["text"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "echo".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 5_000,
            ..Default::default()
        },
    }
}

fn echo_fn(
    args: serde_json::Value,
    _ctx: &ExecutionContext,
) -> Result<ToolResult, minds_tool_system::executor::ToolError> {
    let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
    Ok(ToolResult::text(text.to_string(), 0))
}

#[test]
fn e2e_tool_registration_and_execution() {
    // 1. Register tool
    let mut registry = ToolRegistry::new();
    let mut executor = NativeExecutor::new();

    let tool = make_echo_tool();
    registry.register(tool.clone());
    executor.register("echo", echo_fn);

    // 2. Verify registration
    let found = registry.get("echo");
    assert!(found.is_some());
    assert_eq!(found.unwrap().id, "echo");

    // 3. Execute tool
    let ctx = ExecutionContext::new("test-session".to_string());
    let result = executor.execute(&tool, json!({"text": "hello"}), &ctx);
    assert!(result.is_ok());
    let result = result.unwrap();
    assert!(result.is_success());
}

#[test]
fn e2e_permission_check() {
    let tool = make_echo_tool();
    let manager = ToolPermissionManager::new(PolicyMode::AskBeforeWrite);

    // Read-only tool should be auto-approved
    let decision = manager.check(&tool, &json!({"text": "hello"}));
    assert!(matches!(
        decision,
        minds_tool_system::permission::PermissionDecision::Allow
    ));
}

#[test]
fn e2e_trace_recording() {
    let mut registry = ToolRegistry::new();
    let mut executor = NativeExecutor::new();

    let tool = make_echo_tool();
    registry.register(tool.clone());
    executor.register("echo", echo_fn);

    // Create trace recorder
    let recorder = Arc::new(Mutex::new(TraceRecorder::new()));

    // Execute with trace - should not panic
    let ctx =
        ExecutionContext::new("test-session".to_string()).with_trace_recorder(recorder.clone());
    let result = executor.execute(&tool, json!({"text": "hello"}), &ctx);
    assert!(result.is_ok());
}

#[test]
fn e2e_audit_persistence() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("audit.db");

    let audit = AuditLog::open(&db_path).unwrap();

    let entry = minds_tool_system::audit::AuditEntryRef {
        session_id: "test-session".to_string(),
        tool_id: "echo".to_string(),
        args_hash: "abc123".to_string(),
        status: minds_tool_system::audit::AuditStatus::Success,
        duration_ms: 42,
        error_code: None,
        timestamp: chrono::Utc::now(),
    };

    audit.record(&entry).unwrap();

    // Query back
    let entries = audit
        .query(&minds_tool_system::audit::AuditFilter::default())
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].tool_id, "echo");
}

#[test]
fn e2e_schema_validation() {
    let tool = make_echo_tool();

    // Valid args should pass
    let result =
        minds_tool_system::validate::validate_args(&tool.input_schema, &json!({"text": "hello"}));
    assert!(result.is_ok());

    // Missing required arg should fail
    let result = minds_tool_system::validate::validate_args(&tool.input_schema, &json!({}));
    assert!(result.is_err());
}

#[test]
fn e2e_omp_bridge_conversion() {
    let mut registry = ToolRegistry::new();
    let tool = make_echo_tool();
    registry.register(tool.clone());

    let gateway = Arc::new(minds_tool_system::ToolGateway::new(
        registry,
        Arc::new(NativeExecutor::new()),
        ToolPermissionManager::new(PolicyMode::default()),
    ));

    let host_tools = minds_tool_system::omp_bridge::build_host_tools(
        &gateway,
        Default::default(),
        Default::default(),
    );

    assert_eq!(host_tools.len(), 1);
    assert_eq!(host_tools[0].definition().name, "echo");
}

/// S1 acceptance: a rule written through the shared gateway (what the tools
/// page does) is the rule the HostTool path judges the next call by.
#[test]
fn e2e_permission_change_reaches_host_tool_path() {
    let mut registry = ToolRegistry::new();
    registry.register(make_echo_tool());
    let mut native = NativeExecutor::new();
    native.register("echo", echo_fn);
    let gateway = Arc::new(minds_tool_system::ToolGateway::new(
        registry,
        Arc::new(native),
        ToolPermissionManager::new(PolicyMode::default()),
    ));
    let ctx = minds_tool_system::CallContext::agent("s-1");
    let call = || {
        minds_tool_system::omp_bridge::handle_call(&gateway, "echo", json!({"text": "hi"}), &ctx)
    };

    assert_eq!(call(), "hi");

    gateway
        .permissions()
        .write()
        .unwrap()
        .add_rule(minds_tool_system::ToolRule {
            pattern: "echo".into(),
            decision: minds_tool_system::RuleDecision::Deny,
            reason: Some("blocked on tools page".into()),
        });

    assert_eq!(call(), "Permission denied: blocked on tools page");
}
