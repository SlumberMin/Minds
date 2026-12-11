//! OMP bridge — convert MTS tools to OMP HostTools.
//!
//! This module bridges the Minds Tool System to the OMP runtime. It converts
//! `ToolManifest` definitions into `omp_rpc::HostTool` instances that OMP can
//! discover and invoke via the `host_tool_call` RPC.
//!
//! The bridge is the integration point described in the MTS architecture:
//! all MTS tools run on the Rust host, and OMP calls back via HostTool.

use std::sync::Arc;

use omp_rpc::{HostTool, HostToolOutput};
use serde_json::{Map, Value};

use crate::executor::{ExecutionContext, NativeExecutor, ToolExecutor};
use crate::manifest::ToolManifest;
use crate::permission::{PermissionDecision, ToolPermissionManager};
use crate::registry::ToolRegistry;
use crate::validate;

/// Convert the tool registry into OMP HostTools.
///
/// Each tool in the registry becomes a HostTool with a handler that:
/// 1. Validates arguments against the tool's input schema
/// 2. Checks permissions
/// 3. Executes the tool via the native executor
/// 4. Returns the result as a HostToolOutput
pub fn build_host_tools(
    registry: &ToolRegistry,
    executor: Arc<NativeExecutor>,
    permissions: Arc<ToolPermissionManager>,
) -> Vec<HostTool> {
    registry
        .all()
        .into_iter()
        .filter_map(|manifest| {
            // Only convert native tools — other executor types need their own bridges
            if !matches!(
                manifest.executor,
                crate::manifest::ExecutorRef::Native { .. }
            ) {
                return None;
            }

            Some(manifest_to_host_tool(manifest, &executor, &permissions))
        })
        .collect()
}

/// Convert a single tool manifest to a HostTool.
fn manifest_to_host_tool(
    manifest: &ToolManifest,
    executor: &Arc<NativeExecutor>,
    permissions: &Arc<ToolPermissionManager>,
) -> HostTool {
    let input_schema = manifest
        .input_schema
        .as_object()
        .cloned()
        .unwrap_or_default();

    let tool_name = manifest.name.clone();
    let tool_manifest = manifest.clone();
    let exec = Arc::clone(executor);
    let perm = Arc::clone(permissions);

    HostTool::new(
        &manifest.id,
        &manifest.description,
        input_schema,
        move |args: Map<String, Value>, _ctx| {
            let args_value = Value::Object(args);

            // Step 1: Schema validation
            if let Err(errors) = validate::validate_args(&tool_manifest.input_schema, &args_value) {
                let message = errors.join("; ");
                return Ok(HostToolOutput::Text(format!("Validation error: {message}")));
            }

            // Step 2: Permission check
            match perm.check(&tool_manifest, &args_value) {
                PermissionDecision::Allow => {}
                PermissionDecision::Ask { reason } => {
                    return Ok(HostToolOutput::Text(format!(
                        "Permission required: {reason}"
                    )));
                }
                PermissionDecision::Deny { reason } => {
                    return Ok(HostToolOutput::Text(format!("Permission denied: {reason}")));
                }
            }

            // Step 3: Execute
            let exec_ctx = ExecutionContext::new("omp-session".into()).with_timeout(
                std::time::Duration::from_millis(tool_manifest.execution.timeout_ms),
            );

            match exec.execute(&tool_manifest, args_value, &exec_ctx) {
                Ok(result) => {
                    let text = result
                        .text_content()
                        .unwrap_or("(no text output)")
                        .to_string();
                    Ok(HostToolOutput::Text(text))
                }
                Err(e) => Ok(HostToolOutput::Text(format!("Execution error: {e}"))),
            }
        },
    )
    .label(&tool_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
    use crate::permission::PolicyMode;
    use serde_json::json;

    fn make_tool(id: &str) -> ToolManifest {
        ToolManifest {
            id: id.into(),
            name: id.into(),
            description: format!("{id} tool"),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string" }
                }
            }),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: id.into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations {
                read_only_hint: true,
                ..Default::default()
            },
            execution: ExecutionPolicy::default(),
        }
    }

    #[test]
    fn build_host_tools_converts_native_tools() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("echo"));

        let executor = Arc::new(NativeExecutor::new());
        let permissions = Arc::new(ToolPermissionManager::new(PolicyMode::default()));

        let tools = build_host_tools(&registry, executor, permissions);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].definition().name, "echo");
    }

    #[test]
    fn non_native_tools_are_skipped() {
        let mut registry = ToolRegistry::new();
        let mut tool = make_tool("mcp_tool");
        tool.executor = ExecutorRef::Mcp {
            server: "test".into(),
            tool: "test".into(),
        };
        registry.register(tool);

        let executor = Arc::new(NativeExecutor::new());
        let permissions = Arc::new(ToolPermissionManager::new(PolicyMode::default()));

        let tools = build_host_tools(&registry, executor, permissions);
        assert!(tools.is_empty());
    }
}
