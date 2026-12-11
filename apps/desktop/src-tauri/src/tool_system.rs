//! MTS assembly — build the tool registry, executors, and permission manager.
//!
//! This module constructs the `MtsState` from the tool-system, tool-desktop,
//! and tool-developer crates and exposes it for Tauri managed state.

use std::sync::{Arc, Mutex};

use minds_tool_system::{
    ExecutionContext, McpExecutor, NativeExecutor, PolicyMode, RoutingExecutor, ScriptExecutor,
    ToolError, ToolExecutor, ToolPermissionManager, ToolRegistry, ToolResult,
};
use serde_json::Value;

use minds_tool_system::ToolManifest;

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
    pub registry: Mutex<ToolRegistry>,
    pub executor: RoutingExecutor,
    pub mcp: Arc<Mutex<McpExecutor>>,
    pub permissions: Mutex<ToolPermissionManager>,
}

/// Build the MTS state with all built-in tool packs registered.
pub fn build() -> MtsState {
    let mut registry = ToolRegistry::new();
    let mut native = NativeExecutor::new();

    minds_tool_desktop::register(&mut registry, &mut native);
    minds_tool_developer::register(&mut registry, &mut native);

    let script = ScriptExecutor;
    let mcp = Arc::new(Mutex::new(McpExecutor::new()));
    let shared_mcp = SharedMcpExecutor(Arc::clone(&mcp));

    let executor = RoutingExecutor::new()
        .with_native(Arc::new(native))
        .with_script(Arc::new(script))
        .with_mcp(Arc::new(shared_mcp));

    let permissions = ToolPermissionManager::new(PolicyMode::default());

    MtsState {
        registry: Mutex::new(registry),
        executor,
        mcp,
        permissions: Mutex::new(permissions),
    }
}
