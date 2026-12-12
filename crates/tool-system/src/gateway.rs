//! Tool gateway — the single execution entry point (ADR-0017).
//!
//! Every tool call, whether the agent makes it through a HostTool or the user
//! runs it from the tools page, goes through [`ToolGateway::invoke`]. The
//! gateway owns the one registry, the one executor and the one permission
//! manager the app has, so a rule changed on the tools page is the rule the
//! next agent call is judged by.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::audit::{AuditEntryRef, AuditLog, AuditStatus, hash_args};
use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::ToolManifest;
use crate::permission::{PermissionDecision, ToolPermissionManager};
use crate::registry::ToolRegistry;
use crate::result::{ToolResult, ToolStatus};
use minds_agent_trace::{ErrorCategory, ErrorEvidence};
use minds_recovery::{RecoveryEngine, RecoveryRequest};

use crate::validate;

/// Who started a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The agent, through a HostTool callback.
    Agent,
    /// The user, from the tools page.
    Manual,
}

/// Per-call facts the gateway judges and records a call with.
#[derive(Debug, Clone)]
pub struct CallContext {
    /// The real session id when known; see [`CallContext::session_label`].
    pub session_id: String,
    pub origin: Origin,
    /// Overrides the manifest timeout when set.
    pub timeout: Option<Duration>,
    /// Session workspace root, when the caller knows it (agent calls via
    /// the OMP bridge supply the session cwd). File tools confine paths to
    /// it; manual calls leave it unset.
    pub workspace: Option<std::path::PathBuf>,
}

impl CallContext {
    pub fn agent(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            origin: Origin::Agent,
            timeout: None,
            workspace: None,
        }
    }

    pub fn manual(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            origin: Origin::Manual,
            timeout: None,
            workspace: None,
        }
    }

    pub fn with_workspace(mut self, workspace: std::path::PathBuf) -> Self {
        self.workspace = Some(workspace);
        self
    }
}

/// What happened to a call.
#[derive(Debug, Clone)]
pub enum GatewayOutcome {
    /// The tool ran; its own result may still be an error.
    Completed(ToolResult),
    /// The arguments did not match the schema.
    Invalid(Vec<String>),
    /// Policy refused the call, or the user did.
    Denied { reason: String },
}

/// A call the rules say needs the user's confirmation (S4).
#[derive(Debug, Clone)]
pub struct ApprovalAsk {
    pub session_id: String,
    pub tool_id: String,
    pub tool_name: String,
    pub reason: String,
    /// Paths named in the arguments, with `true` for a write.
    pub paths: Vec<(String, bool)>,
}

/// The user's answer, or the lack of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalAnswer {
    Approved,
    Denied {
        reason: String,
    },
    /// Nobody answered in time; treated as a denial.
    TimedOut,
}

/// Puts an [`ApprovalAsk`] in front of the user and blocks until answered.
///
/// HostTool callbacks are synchronous, so the gateway cannot suspend them;
/// it blocks the callback thread instead, bounded by `timeout`.
pub trait ToolApprover: Send + Sync {
    fn ask(&self, ask: &ApprovalAsk, timeout: Duration) -> ApprovalAnswer;
}

/// How long an approval card may stay unanswered before it counts as a no.
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);

/// A handle on the one gateway, comparable by identity so launch descriptions
/// that carry it can still derive `PartialEq`.
#[derive(Clone)]
pub struct SharedGateway(pub Arc<ToolGateway>);

impl std::fmt::Debug for SharedGateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedGateway")
    }
}

impl PartialEq for SharedGateway {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SharedGateway {}

/// The shared tool assembly.
pub struct ToolGateway {
    registry: Arc<Mutex<ToolRegistry>>,
    executor: Arc<dyn ToolExecutor>,
    permissions: Arc<RwLock<ToolPermissionManager>>,
    /// Where every call is recorded (S3); `None` until the host knows its
    /// data directory, in which case calls run unrecorded.
    audit_path: RwLock<Option<PathBuf>>,
    approver: RwLock<Option<Arc<dyn ToolApprover>>>,
    /// Recovery policy template; a fresh engine is built per call so the
    /// attempt budget is scoped to that call and cannot leak across calls.
    recovery_policy: minds_recovery::RecoveryPolicy,
}

impl ToolGateway {
    pub fn new(
        registry: ToolRegistry,
        executor: Arc<dyn ToolExecutor>,
        permissions: ToolPermissionManager,
    ) -> Self {
        Self {
            registry: Arc::new(Mutex::new(registry)),
            executor,
            permissions: Arc::new(RwLock::new(permissions)),
            audit_path: RwLock::new(None),
            approver: RwLock::new(None),
            recovery_policy: minds_recovery::RecoveryPolicy::default(),
        }
    }

    /// Route `Ask` decisions for agent calls to the host's approval cards.
    pub fn set_approver(&self, approver: Arc<dyn ToolApprover>) {
        if let Ok(mut slot) = self.approver.write() {
            *slot = Some(approver);
        }
    }

    /// Record every later call in the audit database at `path`.
    pub fn set_audit_path(&self, path: PathBuf) {
        if let Ok(mut slot) = self.audit_path.write() {
            *slot = Some(path);
        }
    }

    pub fn registry(&self) -> &Arc<Mutex<ToolRegistry>> {
        &self.registry
    }

    pub fn executor(&self) -> &Arc<dyn ToolExecutor> {
        &self.executor
    }

    pub fn permissions(&self) -> &Arc<RwLock<ToolPermissionManager>> {
        &self.permissions
    }

    /// A clone of the manifest as registered now.
    pub fn manifest(&self, tool_id: &str) -> Result<ToolManifest, ToolError> {
        let registry = self
            .registry
            .lock()
            .map_err(|e| ToolError::Executor(format!("registry lock: {e}")))?;
        registry
            .get(tool_id)
            .cloned()
            .ok_or_else(|| ToolError::NotFound(tool_id.to_string()))
    }

    /// The permission decision under the rules in force right now.
    pub fn check(
        &self,
        tool: &ToolManifest,
        args: &Value,
    ) -> Result<PermissionDecision, ToolError> {
        let permissions = self
            .permissions
            .read()
            .map_err(|e| ToolError::Executor(format!("permission lock: {e}")))?;
        Ok(permissions.check(tool, args))
    }

    /// Validate, judge and run one call, and record it in the audit log.
    ///
    /// This is the only place calls are audited, for both origins, so the
    /// tools page must not record a manual call a second time.
    pub fn invoke(
        &self,
        tool_id: &str,
        args: Value,
        ctx: &CallContext,
    ) -> Result<GatewayOutcome, ToolError> {
        let args_hash = hash_args(&args);
        let start = Instant::now();
        let result = self.invoke_unrecorded(tool_id, args, ctx);
        let (status, error_code) = audit_status(&result);
        self.record(AuditEntryRef {
            session_id: ctx.session_id.clone(),
            tool_id: tool_id.to_string(),
            args_hash,
            status,
            duration_ms: start.elapsed().as_millis() as u64,
            error_code,
            timestamp: chrono::Utc::now(),
        });
        result
    }

    /// Best effort: a failed write never turns into a failed call.
    fn record(&self, entry: AuditEntryRef) {
        let path = self.audit_path.read().ok().and_then(|p| p.clone());
        let Some(path) = path else { return };
        match AuditLog::open(&path).and_then(|log| log.record(&entry)) {
            Ok(_) => {}
            Err(e) => tracing::warn!("audit write failed: {e}"),
        }
    }

    fn invoke_unrecorded(
        &self,
        tool_id: &str,
        args: Value,
        ctx: &CallContext,
    ) -> Result<GatewayOutcome, ToolError> {
        let tool = self.manifest(tool_id)?;
        if let Err(issues) = validate::validate_args(&tool.input_schema, &args) {
            let errors: Vec<String> = issues.iter().map(|issue| issue.to_string()).collect();
            return Ok(GatewayOutcome::Invalid(errors));
        }
        match self.check(&tool, &args)? {
            PermissionDecision::Allow => {}
            PermissionDecision::Ask { reason } => {
                if let Some(denied) = self.confirm(&tool, &args, ctx, reason) {
                    return Ok(denied);
                }
            }
            PermissionDecision::Deny { reason } => {
                return Ok(GatewayOutcome::Denied { reason });
            }
        }
        let timeout = ctx
            .timeout
            .unwrap_or_else(|| Duration::from_millis(tool.execution.timeout_ms));
        let mut exec_ctx = ExecutionContext::new(ctx.session_id.clone()).with_timeout(timeout);
        if let Some(workspace) = &ctx.workspace {
            exec_ctx = exec_ctx.with_workspace(workspace.clone());
        }
        let idempotent = tool.annotations.idempotent_hint;
        let mut recovery_engine = RecoveryEngine::new(self.recovery_policy.clone());
        // Recovery loop (Phase 4): re-issue only when the recovery engine
        // decides Retry — a transient category, an idempotent tool, and
        // attempts left. Args are not modified; corrections escalate.
        loop {
            match self.executor.execute(&tool, args.clone(), &exec_ctx) {
                Ok(result) => {
                    let failure = failure_of_result(&result);
                    let should_retry = failure.is_some_and(|(category, message)| {
                        should_retry(&mut recovery_engine, category, &message, idempotent)
                    });
                    if should_retry {
                        continue;
                    }
                    return Ok(GatewayOutcome::Completed(result));
                }
                Err(error) => {
                    let (category, message) = failure_of_error(&error);
                    if should_retry(&mut recovery_engine, category, &message, idempotent) {
                        continue;
                    }
                    return Err(error);
                }
            }
        }
    }
}

impl ToolGateway {
    /// `None` when the user approved; otherwise the denial to return.
    ///
    /// Only agent calls have a session with an approval card. A manual call
    /// that needs confirmation is refused with the reason, so the tools page
    /// never runs it unconfirmed.
    fn confirm(
        &self,
        tool: &ToolManifest,
        args: &Value,
        ctx: &CallContext,
        reason: String,
    ) -> Option<GatewayOutcome> {
        let approver = self.approver.read().ok().and_then(|a| a.clone());
        let (Origin::Agent, Some(approver)) = (ctx.origin, approver) else {
            return Some(GatewayOutcome::Denied {
                reason: format!("confirmation required: {reason}"),
            });
        };
        let ask = ApprovalAsk {
            session_id: ctx.session_id.clone(),
            tool_id: tool.id.clone(),
            tool_name: tool.name.clone(),
            reason,
            paths: crate::permission::path_args(args)
                .into_iter()
                .map(|p| (p, !tool.is_read_only()))
                .collect(),
        };
        match approver.ask(&ask, APPROVAL_TIMEOUT) {
            ApprovalAnswer::Approved => None,
            ApprovalAnswer::Denied { reason } => Some(GatewayOutcome::Denied {
                reason: format!("user denied: {reason}"),
            }),
            ApprovalAnswer::TimedOut => Some(GatewayOutcome::Denied {
                reason: "approval timed out; treated as denied".into(),
            }),
        }
    }
}

fn audit_status(result: &Result<GatewayOutcome, ToolError>) -> (AuditStatus, Option<String>) {
    match result {
        Ok(GatewayOutcome::Completed(r)) if r.is_success() => (AuditStatus::Success, None),
        Ok(GatewayOutcome::Completed(r)) => {
            let status = match r.status {
                crate::result::ToolStatus::Cancelled => AuditStatus::Cancelled,
                crate::result::ToolStatus::TimedOut => AuditStatus::TimedOut,
                _ => AuditStatus::Error,
            };
            (status, None)
        }
        Ok(GatewayOutcome::Denied { .. }) => {
            (AuditStatus::Denied, Some("permission_denied".into()))
        }
        Ok(GatewayOutcome::Invalid(_)) => (AuditStatus::Error, Some("invalid_args".into())),
        Err(ToolError::TimedOut(_)) => (AuditStatus::TimedOut, Some("timed_out".into())),
        Err(ToolError::Cancelled) => (AuditStatus::Cancelled, Some("cancelled".into())),
        Err(ToolError::PermissionDenied(_)) => {
            (AuditStatus::Denied, Some("permission_denied".into()))
        }
        Err(e) => (AuditStatus::Error, Some(e.to_string())),
    }
}

/// Ask the (per-call) recovery engine whether this failure may be re-issued.
/// Registration happens on every failure so the attempt cap is real.
fn should_retry(
    engine: &mut RecoveryEngine,
    category: ErrorCategory,
    message: &str,
    idempotent: bool,
) -> bool {
    engine
        .decide(&RecoveryRequest {
            category,
            message,
            idempotent,
        })
        .should_retry()
}

/// Classify a failed tool result, if it failed.
fn failure_of_result(result: &ToolResult) -> Option<(ErrorCategory, String)> {
    let ToolStatus::Error { code, recoverable } = &result.status else {
        return None;
    };
    let message = result
        .content
        .iter()
        .find_map(|content| match content {
            crate::result::ToolContent::Text { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| code.clone());
    let category = minds_agent_trace::error::classify(&ErrorEvidence {
        message: Some(&message),
        code: Some(code),
        exit_code: result.metadata.exit_code,
        recoverable: Some(*recoverable),
    });
    Some((category, message))
}

/// Classify an executor error into category + model-readable message.
fn failure_of_error(error: &ToolError) -> (ErrorCategory, String) {
    let (message, code): (String, Option<&str>) = match error {
        ToolError::NotFound(_) => ("tool not found".into(), Some("tool-not-found")),
        ToolError::ValidationFailed(_) => {
            ("schema validation failed".into(), Some("invalid-argument"))
        }
        ToolError::PermissionDenied(_) => ("permission denied".into(), Some("permission-denied")),
        ToolError::TimedOut(_) => ("execution timed out".into(), Some("timeout")),
        ToolError::Cancelled => ("execution cancelled".into(), Some("cancelled")),
        ToolError::Executor(detail) => (detail.clone(), None),
    };
    let category = minds_agent_trace::error::classify(&ErrorEvidence {
        message: Some(&message),
        code,
        exit_code: None,
        recoverable: None,
    });
    (category, message)
}

impl GatewayOutcome {
    /// The outcome as the standard result shape both callers return, so a
    /// refused or invalid call reads like any other failed tool result.
    pub fn into_result(self) -> ToolResult {
        match self {
            Self::Completed(result) => result,
            Self::Invalid(errors) => ToolResult::error("invalid_args", errors.join("; "), 0),
            Self::Denied { reason } => ToolResult::error("permission_denied", reason, 0),
        }
    }
}

#[cfg(test)]
mod tests {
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
}
