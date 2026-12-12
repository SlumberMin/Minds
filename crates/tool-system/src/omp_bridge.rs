//! OMP bridge — expose the gateway's native tools as OMP HostTools.
//!
//! Each HostTool handler is a thin call into [`ToolGateway::invoke`]: the
//! bridge holds no registry or permission state of its own (ADR-0017), so the
//! rules the tools page edits are the rules an agent call is judged by.

use std::sync::{Arc, RwLock};

use omp_rpc::{HostTool, HostToolOutput};
use serde_json::{Map, Value};

use crate::gateway::{CallContext, GatewayOutcome, ToolGateway};
use crate::manifest::ExecutorRef;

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
            let tool_id = manifest.id.clone();
            HostTool::new(
                &manifest.id,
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
                    Ok(HostToolOutput::Text(handle_call(
                        &gateway,
                        &tool_id,
                        Value::Object(args),
                        &call_ctx,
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
    use crate::executor::NativeExecutor;
    use crate::manifest::{ExecutionPolicy, Platform, ToolAnnotations, ToolCategory, ToolManifest};
    use crate::permission::{PolicyMode, ToolPermissionManager};
    use crate::registry::ToolRegistry;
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
        let tools = build_host_tools(&gw, SessionCell::default(), Default::default());
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].definition().name, "echo");
    }

    #[test]
    fn an_unbound_session_is_labelled_with_the_call_id() {
        let cell = SessionCell::default();
        assert_eq!(session_label(&cell, "c1"), "omp-unbound:c1");
        *cell.write().unwrap() = "s-1".into();
        assert_eq!(session_label(&cell, "c1"), "s-1");
    }
}
