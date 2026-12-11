//! Desktop Tools Pack — Windows-specific tools for window management and system info.
//!
//! These tools provide access to the Windows desktop environment: listing windows,
//! getting display information, and querying system resources. All tools are
//! Windows-only and use the `windows` crate for Win32 API access.

use minds_tool_system::executor::NativeExecutor;
use minds_tool_system::manifest::ToolManifest;
use minds_tool_system::registry::ToolRegistry;

#[cfg(windows)]
mod system;
#[cfg(windows)]
mod window;

/// Register all desktop tools with the registry and executor.
pub fn register(registry: &mut ToolRegistry, executor: &mut NativeExecutor) {
	#[cfg(windows)]
	{
		// Window tools
		registry.register(window::list_windows_manifest());
		registry.register(window::get_active_window_manifest());
		registry.register(window::get_display_info_manifest());
		executor.register("list_windows", window::list_windows_fn);
		executor.register("get_active_window", window::get_active_window_fn);
		executor.register("get_display_info", window::get_display_info_fn);

		// System tools
		registry.register(system::system_info_manifest());
		registry.register(system::memory_usage_manifest());
		registry.register(system::list_processes_manifest());
		executor.register("system_info", system::system_info_fn);
		executor.register("memory_usage", system::memory_usage_fn);
		executor.register("list_processes", system::list_processes_fn);
	}
}

/// Get all desktop tool manifests.
pub fn manifests() -> Vec<ToolManifest> {
	let mut tools = Vec::new();
	#[cfg(windows)]
	{
		tools.push(window::list_windows_manifest());
		tools.push(window::get_active_window_manifest());
		tools.push(window::get_display_info_manifest());
		tools.push(system::system_info_manifest());
		tools.push(system::memory_usage_manifest());
		tools.push(system::list_processes_manifest());
	}
	tools
}
