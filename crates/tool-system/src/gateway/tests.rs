use super::*;
use crate::executor::NativeExecutor;
use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
use crate::permission::{PolicyMode, RuleDecision, ToolRule};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

fn tool(id: &str) -> ToolManifest {
    ToolManifest {
        id: id.into(),
        name: id.into(),
        description: id.into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({"type": "object", "properties": {"n": {"type": "integer"}}}),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: id.into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy::default(),
    }
}

fn counting_gateway(calls: Arc<AtomicUsize>) -> ToolGateway {
    let mut registry = ToolRegistry::new();
    registry.register(tool("count"));
    let mut native = NativeExecutor::new();
    native.register("count", move |_args, _ctx| {
        calls.fetch_add(1, Ordering::SeqCst);
        Ok(ToolResult::text("ran", 0))
    });
    ToolGateway::new(
        registry,
        Arc::new(native),
        ToolPermissionManager::new(PolicyMode::default()),
    )
}

/// A tool that times out (as a returned error result) on its first
/// attempt and succeeds on the second.
fn flaky_gateway(calls: Arc<AtomicUsize>, idempotent: bool) -> ToolGateway {
    let mut manifest = tool("flaky");
    manifest.annotations.idempotent_hint = idempotent;
    let mut registry = ToolRegistry::new();
    registry.register(manifest);
    let mut native = NativeExecutor::new();
    native.register("flaky", move |_args, _ctx| {
        let attempt = calls.fetch_add(1, Ordering::SeqCst);
        if attempt == 0 {
            Ok(ToolResult::error("timeout", "execution timed out", 0))
        } else {
            Ok(ToolResult::text("recovered", 0))
        }
    });
    ToolGateway::new(
        registry,
        Arc::new(native),
        ToolPermissionManager::new(PolicyMode::default()),
    )
}

#[test]
fn idempotent_transient_failure_is_retried() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gateway = flaky_gateway(Arc::clone(&calls), true);
    let outcome = gateway
        .invoke("flaky", json!({}), &CallContext::manual("m"))
        .unwrap();
    let result = outcome.into_result();
    assert!(result.is_success(), "expected recovery, got {result:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn non_idempotent_failure_is_never_retried() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gateway = flaky_gateway(Arc::clone(&calls), false);
    let outcome = gateway
        .invoke("flaky", json!({}), &CallContext::manual("m"))
        .unwrap();
    let result = outcome.into_result();
    assert!(!result.is_success());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_denied_manual_call_does_not_run() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gateway = counting_gateway(Arc::clone(&calls));
    gateway.permissions().write().unwrap().add_rule(ToolRule {
        pattern: "count".into(),
        decision: RuleDecision::Deny,
        reason: Some("blocked".into()),
    });
    let outcome = gateway
        .invoke("count", json!({}), &CallContext::manual("m"))
        .unwrap();
    assert!(matches!(outcome, GatewayOutcome::Denied { .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let result = outcome.into_result();
    assert!(!result.is_success());
}

#[test]
fn invalid_args_do_not_run() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gateway = counting_gateway(Arc::clone(&calls));
    let outcome = gateway
        .invoke("count", json!({"n": "x"}), &CallContext::manual("m"))
        .unwrap();
    assert!(matches!(outcome, GatewayOutcome::Invalid(_)));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn every_call_is_audited_under_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("audit.db");
    let gateway = counting_gateway(Arc::new(AtomicUsize::new(0)));
    gateway.set_audit_path(db.clone());
    gateway
        .invoke("count", json!({}), &CallContext::agent("s-real"))
        .unwrap();
    gateway.permissions().write().unwrap().add_rule(ToolRule {
        pattern: "count".into(),
        decision: RuleDecision::Deny,
        reason: None,
    });
    gateway
        .invoke("count", json!({}), &CallContext::manual("m"))
        .unwrap();
    let rows = AuditLog::open(&db)
        .unwrap()
        .query(&Default::default())
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|r| r.session_id == "s-real" && r.status == AuditStatus::Success)
    );
    assert!(
        rows.iter()
            .any(|r| r.session_id == "m" && r.status == AuditStatus::Denied)
    );
}

struct Fixed(ApprovalAnswer, Arc<AtomicUsize>);
impl ToolApprover for Fixed {
    fn ask(&self, _ask: &ApprovalAsk, _timeout: Duration) -> ApprovalAnswer {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.clone()
    }
}

fn ask_gateway(answer: ApprovalAnswer) -> (ToolGateway, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let asked = Arc::new(AtomicUsize::new(0));
    let gateway = counting_gateway(Arc::clone(&calls));
    gateway.permissions().write().unwrap().add_rule(ToolRule {
        pattern: "count".into(),
        decision: RuleDecision::Ask,
        reason: None,
    });
    gateway.set_approver(Arc::new(Fixed(answer, Arc::clone(&asked))));
    (gateway, calls, asked)
}

#[test]
fn session_mode_changes_only_the_fallback_for_that_call() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gateway = counting_gateway(calls.clone());
    let mut manifest = tool("count");
    manifest.annotations = ToolAnnotations::default();
    gateway
        .registry()
        .lock()
        .unwrap()
        .register(manifest.clone());
    let mut full = CallContext::agent("a");
    full.session_mode = Some(PolicyMode::Yolo);
    let run = |ctx: &CallContext| {
        gateway
            .invoke("count", json!({}), ctx)
            .unwrap()
            .into_result()
            .is_success()
    };
    assert!(run(&full));
    assert!(!run(&CallContext::agent("b")));
    assert!(!run(&CallContext::manual("manual")));

    for annotations in [
        ToolAnnotations {
            destructive_hint: true,
            ..Default::default()
        },
        ToolAnnotations {
            requires_input_control: true,
            ..Default::default()
        },
        ToolAnnotations {
            requires_screen_capture: true,
            read_only_hint: true,
            ..Default::default()
        },
        ToolAnnotations {
            requires_admin: true,
            ..Default::default()
        },
    ] {
        manifest.annotations = annotations;
        gateway
            .registry()
            .lock()
            .unwrap()
            .register(manifest.clone());
        assert!(!run(&full));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let (gateway, calls, asks) = ask_gateway(ApprovalAnswer::TimedOut);
    let outcome = gateway.invoke("count", json!({}), &full).unwrap();
    assert!(matches!(outcome, GatewayOutcome::Denied { .. }));
    assert_eq!(asks.load(Ordering::SeqCst), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn an_ask_goes_to_the_approver_and_runs_when_approved() {
    let (gateway, calls, asked) = ask_gateway(ApprovalAnswer::Approved);
    let outcome = gateway
        .invoke("count", json!({}), &CallContext::agent("s"))
        .unwrap();
    assert!(matches!(outcome, GatewayOutcome::Completed(_)));
    assert_eq!(
        (asked.load(Ordering::SeqCst), calls.load(Ordering::SeqCst)),
        (1, 1)
    );
}

#[test]
fn a_denied_or_unanswered_ask_does_not_run() {
    for answer in [
        ApprovalAnswer::Denied {
            reason: "no".into(),
        },
        ApprovalAnswer::TimedOut,
    ] {
        let (gateway, calls, _) = ask_gateway(answer);
        let outcome = gateway
            .invoke("count", json!({}), &CallContext::agent("s"))
            .unwrap();
        assert!(matches!(outcome, GatewayOutcome::Denied { .. }));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn a_manual_ask_is_refused_without_a_card() {
    let (gateway, calls, asked) = ask_gateway(ApprovalAnswer::Approved);
    let outcome = gateway
        .invoke("count", json!({}), &CallContext::manual("m"))
        .unwrap();
    assert!(matches!(outcome, GatewayOutcome::Denied { .. }));
    assert_eq!(
        (asked.load(Ordering::SeqCst), calls.load(Ordering::SeqCst)),
        (0, 0)
    );
}

#[test]
fn an_allowed_manual_call_runs_once() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gateway = counting_gateway(Arc::clone(&calls));
    let outcome = gateway
        .invoke("count", json!({"n": 1}), &CallContext::manual("m"))
        .unwrap();
    assert!(matches!(outcome, GatewayOutcome::Completed(_)));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
