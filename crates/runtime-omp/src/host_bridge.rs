//! OMP bridge — expose the gateway's native tools as OMP HostTools.
//!
//! Each HostTool handler is a thin call into [`ToolGateway::invoke`]: the
//! bridge holds no registry or permission state of its own (ADR-0017), so the
//! rules the tools page edits are the rules an agent call is judged by.

use std::sync::{Arc, RwLock};

use omp_rpc::{HostTool, HostToolOutput};
use serde_json::{Map, Value};

use minds_tool_system::gateway::{CallContext, GatewayOutcome, ToolGateway};
use minds_tool_system::manifest::ExecutorRef;

/// The host supplies the fallback for this process. Never look up a grant
/// by a reported session id: a warm process may still report its old id.
pub type SessionToolMode =
    Arc<dyn Fn(&CallContext, &str, &Value) -> minds_tool_system::PolicyMode + Send + Sync>;

/// The id of the session the runtime is on, updated by the adapter.
///
/// Empty until the adapter knows it (a warm process starts session-less).
pub type SessionCell = Arc<RwLock<String>>;

/// The session label an agent call is recorded under.
///
/// The real session id comes from the cell the adapter fills once OMP reports
/// the session it is bound to; OMP's `HostToolContext` itself only carries the
/// tool call id. Degraded case: a warm process before its first session has no
/// id yet, so the row falls back to `omp-unbound:<tool call id>` and still says
/// which call it was.
pub fn session_label(session: &SessionCell, tool_call_id: &str) -> String {
    let current = session.read().map(|s| s.clone()).unwrap_or_default();
    if current.is_empty() {
        format!("omp-unbound:{tool_call_id}")
    } else {
        current
    }
}

/// The session workspace root, filled by the adapter at session start.
/// `None` until the adapter knows a cwd (warm processes before binding).
pub type WorkspaceCell = Arc<RwLock<Option<std::path::PathBuf>>>;

/// Build one HostTool per native tool in the gateway's registry.
pub fn build_host_tools(
    gateway: &Arc<ToolGateway>,
    session: SessionCell,
    workspace: WorkspaceCell,
    mode: Option<SessionToolMode>,
) -> Vec<HostTool> {
    let manifests = match gateway.registry().lock() {
        Ok(registry) => registry.all().into_iter().cloned().collect::<Vec<_>>(),
        Err(_) => return Vec::new(),
    };
    manifests
        .into_iter()
        .filter(|m| matches!(m.executor, ExecutorRef::Native { .. }))
        .map(|manifest| {
            let gateway = Arc::clone(gateway);
            let session = Arc::clone(&session);
            let workspace = Arc::clone(&workspace);
            let mode = mode.clone();
            let tool_id = manifest.id.clone();
            // OMP rejects the entire batch on a single built-in name clash
            // (notably web_search). The gateway keeps the original policy ID.
            HostTool::new(
                format!("minds_{}", manifest.id),
                &manifest.description,
                manifest
                    .input_schema
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                move |args: Map<String, Value>, ctx| {
                    let label = session_label(&session, ctx.tool_call_id());
                    let mut call_ctx = CallContext::agent(label);
                    if let Ok(ws) = workspace.read()
                        && let Some(root) = ws.clone()
                    {
                        call_ctx = call_ctx.with_workspace(root);
                    }
                    let args = Value::Object(args);
                    call_ctx.session_mode =
                        mode.as_ref().map(|get| get(&call_ctx, &tool_id, &args));
                    Ok(HostToolOutput::Text(handle_call(
                        &gateway, &tool_id, args, &call_ctx,
                    )))
                },
            )
            .label(&manifest.name)
        })
        .collect()
}

/// What a HostTool handler returns to the model for one call.
pub fn handle_call(gateway: &ToolGateway, tool_id: &str, args: Value, ctx: &CallContext) -> String {
    match gateway.invoke(tool_id, args, ctx) {
        Ok(GatewayOutcome::Completed(result)) => result
            .text_content()
            .unwrap_or("(no text output)")
            .to_string(),
        Ok(GatewayOutcome::Invalid(errors)) => format!("Validation error: {}", errors.join("; ")),
        Ok(GatewayOutcome::Denied { reason }) => format!("Permission denied: {reason}"),
        Err(e) => format!("Execution error: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_tool_system::executor::NativeExecutor;
    use minds_tool_system::manifest::{
        ExecutionPolicy, Platform, ToolAnnotations, ToolCategory, ToolManifest,
    };
    use minds_tool_system::permission::{PolicyMode, ToolPermissionManager};
    use minds_tool_system::registry::ToolRegistry;
    use serde_json::json;

    fn make_tool(id: &str, executor: ExecutorRef) -> ToolManifest {
        ToolManifest {
            id: id.into(),
            name: id.into(),
            description: format!("{id} tool"),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor,
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations {
                read_only_hint: true,
                ..Default::default()
            },
            execution: ExecutionPolicy::default(),
        }
    }

    fn gateway(tools: Vec<ToolManifest>) -> Arc<ToolGateway> {
        let mut registry = ToolRegistry::new();
        for tool in tools {
            registry.register(tool);
        }
        Arc::new(ToolGateway::new(
            registry,
            Arc::new(NativeExecutor::new()),
            ToolPermissionManager::new(PolicyMode::default()),
        ))
    }

    #[test]
    fn only_native_tools_become_host_tools() {
        let gw = gateway(vec![
            make_tool(
                "echo",
                ExecutorRef::Native {
                    function: "echo".into(),
                },
            ),
            make_tool(
                "mcp_tool",
                ExecutorRef::Mcp {
                    server: "s".into(),
                    tool: "t".into(),
                },
            ),
        ]);
        let tools = build_host_tools(&gw, SessionCell::default(), Default::default(), None);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].definition().name, "minds_echo");
    }

    #[test]
    fn an_unbound_session_is_labelled_with_the_call_id() {
        let cell = SessionCell::default();
        assert_eq!(session_label(&cell, "c1"), "omp-unbound:c1");
        *cell.write().unwrap() = "s-1".into();
        assert_eq!(session_label(&cell, "c1"), "s-1");
    }

    use minds_tool_system::{executor::ExecutionContext, result::ToolResult};
    fn echo_fn(
        args: serde_json::Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, minds_tool_system::executor::ToolError> {
        let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
        Ok(ToolResult::text(text.to_string(), 0))
    }

    #[test]
    fn e2e_omp_bridge_conversion() {
        let mut registry = ToolRegistry::new();
        let tool = make_tool(
            "echo",
            ExecutorRef::Native {
                function: "echo".into(),
            },
        );
        registry.register(tool.clone());

        let gateway = Arc::new(minds_tool_system::ToolGateway::new(
            registry,
            Arc::new(NativeExecutor::new()),
            ToolPermissionManager::new(PolicyMode::default()),
        ));

        let host_tools = build_host_tools(&gateway, Default::default(), Default::default(), None);

        assert_eq!(host_tools.len(), 1);
        assert_eq!(host_tools[0].definition().name, "minds_echo");
    }

    /// S1 acceptance: a rule written through the shared gateway (what the tools
    /// page does) is the rule the HostTool path judges the next call by.
    #[test]
    fn e2e_permission_change_reaches_host_tool_path() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool(
            "echo",
            ExecutorRef::Native {
                function: "echo".into(),
            },
        ));
        let mut native = NativeExecutor::new();
        native.register("echo", echo_fn);
        let gateway = Arc::new(minds_tool_system::ToolGateway::new(
            registry,
            Arc::new(native),
            ToolPermissionManager::new(PolicyMode::default()),
        ));
        let ctx = minds_tool_system::CallContext::agent("s-1");
        let call = || handle_call(&gateway, "echo", json!({"text": "hi"}), &ctx);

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
}
