//! MTS assembly — build the one tool gateway the app has (ADR-0017).
//!
//! The tools page and every OMP runtime share this instance: a permission rule
//! set here is the rule the next HostTool call is judged by.

use std::sync::{Arc, Mutex};

use minds_tool_system::{
    ExecutionContext, McpExecutor, NativeExecutor, PolicyMode, RoutingExecutor, ScriptExecutor,
    SharedGateway, ToolError, ToolExecutor, ToolGateway, ToolManifest, ToolPermissionManager,
    ToolRegistry, ToolResult,
};
use serde_json::Value;

/// Wraps `Arc<Mutex<McpExecutor>>` so it can be shared between the routing
/// executor (read-only execute) and the discovery command (mutable register).
struct SharedMcpExecutor(Arc<Mutex<McpExecutor>>);

impl ToolExecutor for SharedMcpExecutor {
    fn execute(
        &self,
        tool: &ToolManifest,
        args: Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let mcp = self
            .0
            .lock()
            .map_err(|e| ToolError::Executor(format!("{e}")))?;
        mcp.execute(tool, args, ctx)
    }

    fn name(&self) -> &str {
        "mcp"
    }
}

/// The assembled MTS state managed by Tauri.
pub struct MtsState {
    pub gateway: SharedGateway,
    pub mcp: Arc<Mutex<McpExecutor>>,
}

/// Build the MTS state with all built-in tool packs registered.
pub fn build() -> MtsState {
    let mut registry = ToolRegistry::new();
    let mut native = NativeExecutor::new();
    minds_host_tools::register_all(&mut registry, &mut native);

    let mcp = Arc::new(Mutex::new(McpExecutor::new()));
    let executor = RoutingExecutor::new()
        .with_native(Arc::new(native))
        .with_script(Arc::new(ScriptExecutor))
        .with_mcp(Arc::new(SharedMcpExecutor(Arc::clone(&mcp))));

    let gateway = ToolGateway::new(
        registry,
        Arc::new(executor),
        ToolPermissionManager::new(PolicyMode::default()),
    );
    MtsState {
        gateway: SharedGateway(Arc::new(gateway)),
        mcp,
    }
}
