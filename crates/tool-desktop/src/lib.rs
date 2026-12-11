//! Desktop Tools Pack — Windows-specific tools for window management, system info, and UI automation.
//!
//! These tools provide access to the Windows desktop environment: listing windows,
//! getting display information, querying system resources, and automating UI interactions
//! via Windows UI Automation. All tools are Windows-only and use the `windows` crate.

use minds_tool_system::executor::NativeExecutor;
use minds_tool_system::manifest::ToolManifest;
use minds_tool_system::registry::ToolRegistry;

#[cfg(windows)]
mod input;
#[cfg(windows)]
mod screenshot;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod uia;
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

        // UI Automation tools
        registry.register(uia::ui_tree_manifest());
        registry.register(uia::ui_find_manifest());
        registry.register(uia::ui_click_manifest());
        registry.register(uia::ui_type_manifest());
        registry.register(uia::ui_get_value_manifest());
        executor.register("ui_tree", uia::ui_tree_fn);
        executor.register("ui_find", uia::ui_find_fn);
        executor.register("ui_click", uia::ui_click_fn);
        executor.register("ui_type", uia::ui_type_fn);
        executor.register("ui_get_value", uia::ui_get_value_fn);

        // Screenshot tools
        registry.register(screenshot::screenshot_manifest());
        registry.register(screenshot::capture_window_manifest());
        registry.register(screenshot::capture_region_manifest());
        executor.register("screenshot", screenshot::screenshot_fn);
        executor.register("capture_window", screenshot::capture_window_fn);
        executor.register("capture_region", screenshot::capture_region_fn);

        // Input tools
        registry.register(input::key_press_manifest());
        registry.register(input::mouse_click_manifest());
        registry.register(input::mouse_move_manifest());
        executor.register("key_press", input::key_press_fn);
        executor.register("mouse_click", input::mouse_click_fn);
        executor.register("mouse_move", input::mouse_move_fn);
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
        tools.push(uia::ui_tree_manifest());
        tools.push(uia::ui_find_manifest());
        tools.push(uia::ui_click_manifest());
        tools.push(uia::ui_type_manifest());
        tools.push(uia::ui_get_value_manifest());
        tools.push(screenshot::screenshot_manifest());
        tools.push(screenshot::capture_window_manifest());
        tools.push(screenshot::capture_region_manifest());
        tools.push(input::key_press_manifest());
        tools.push(input::mouse_click_manifest());
        tools.push(input::mouse_move_manifest());
    }
    tools
}
