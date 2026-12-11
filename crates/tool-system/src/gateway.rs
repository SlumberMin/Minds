//! Tool gateway — the single execution entry point (ADR-0017).
//!
//! Every tool call, whether the agent makes it through a HostTool or the user
//! runs it from the tools page, goes through [`ToolGateway::invoke`]. The
//! gateway owns the one registry, the one executor and the one permission
//! manager the app has, so a rule changed on the tools page is the rule the
//! next agent call is judged by.

use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde_json::Value;

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::ToolManifest;
use crate::permission::{PermissionDecision, ToolPermissionManager};
use crate::registry::ToolRegistry;
use crate::result::ToolResult;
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
}

impl CallContext {
    pub fn agent(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            origin: Origin::Agent,
            timeout: None,
        }
    }

    pub fn manual(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            origin: Origin::Manual,
            timeout: None,
        }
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

    /// Validate, judge and run one call.
    pub fn invoke(
        &self,
        tool_id: &str,
        args: Value,
        ctx: &CallContext,
    ) -> Result<GatewayOutcome, ToolError> {
        let tool = self.manifest(tool_id)?;
        if let Err(errors) = validate::validate_args(&tool.input_schema, &args) {
            return Ok(GatewayOutcome::Invalid(errors));
        }
        match self.check(&tool, &args)? {
            PermissionDecision::Allow => {}
            PermissionDecision::Ask { reason } => {
                return Ok(GatewayOutcome::Denied {
                    reason: format!("confirmation required: {reason}"),
                });
            }
            PermissionDecision::Deny { reason } => {
                return Ok(GatewayOutcome::Denied { reason });
            }
        }
        let timeout = ctx
            .timeout
            .unwrap_or_else(|| Duration::from_millis(tool.execution.timeout_ms));
        let exec_ctx = ExecutionContext::new(ctx.session_id.clone()).with_timeout(timeout);
        self.executor
            .execute(&tool, args, &exec_ctx)
            .map(GatewayOutcome::Completed)
    }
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
