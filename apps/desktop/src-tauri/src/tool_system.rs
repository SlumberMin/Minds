//! MTS assembly — build the tool registry, executors, and permission manager.
//!
//! This module constructs the `MtsState` from the tool-system, tool-desktop,
//! and tool-developer crates and exposes it for Tauri managed state.

use std::sync::{Arc, Mutex};

use minds_tool_system::{
	McpExecutor, NativeExecutor, PolicyMode, RoutingExecutor, ScriptExecutor,
	ToolPermissionManager, ToolRegistry,
};

/// The assembled MTS state managed by Tauri.
pub struct MtsState {
	pub registry: ToolRegistry,
	pub executor: RoutingExecutor,
	pub permissions: Mutex<ToolPermissionManager>,
}

/// Build the MTS state with all built-in tool packs registered.
pub fn build() -> MtsState {
	let mut registry = ToolRegistry::new();
	let mut native = NativeExecutor::new();

	minds_tool_desktop::register(&mut registry, &mut native);
	minds_tool_developer::register(&mut registry, &mut native);

	let script = ScriptExecutor;
	let mcp = McpExecutor::new();

	let executor = RoutingExecutor::new()
		.with_native(Arc::new(native))
		.with_script(Arc::new(script))
		.with_mcp(Arc::new(mcp));

	let permissions = ToolPermissionManager::new(PolicyMode::default());

	MtsState {
		registry,
		executor,
		permissions: Mutex::new(permissions),
	}
}
