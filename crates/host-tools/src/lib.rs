//! Host-provided tools for the OMP runtime.
//!
//! These tools extend OMP's built-in set with capabilities the host can provide
//! directly: web fetching, notebook editing, and (future) image/video generation.
//! The runtime calls them back via `host_tool_call`, so they run on the host's
//! threads with full access to the network and the file system.
//!
//! Tools are defined using the Minds Tool System (MTS) as `ToolManifest` instances,
//! registered with a `NativeExecutor`, and converted to OMP `HostTool` via the
//! `omp_bridge`.

use std::sync::Arc;

use omp_rpc::HostTool;

mod functions;
mod manifests;
mod notebook;
mod web;

use minds_tool_system::executor::NativeExecutor;
use minds_tool_system::omp_bridge::build_host_tools;
use minds_tool_system::permission::{PolicyMode, ToolPermissionManager};
use minds_tool_system::registry::ToolRegistry;

/// Build all host-provided tools using MTS.
///
/// Creates a ToolRegistry with all tool manifests, registers their implementations
/// with a NativeExecutor, and converts them to OMP HostTools via the bridge.
pub fn build_tools() -> Vec<HostTool> {
    let mut registry = ToolRegistry::new();
    let mut executor = NativeExecutor::new();

    // Register host tools (web, notebook)
    registry.register(manifests::web_fetch_manifest());
    registry.register(manifests::web_search_manifest());
    registry.register(manifests::notebook_edit_manifest());
    functions::register_all(&mut executor);

    // Register developer tools (git, search, file, image)
    minds_tool_developer::register(&mut registry, &mut executor);

    // Register desktop tools (window, system)
    minds_tool_desktop::register(&mut registry, &mut executor);

    // Convert to HostTools via the MTS bridge
    let permissions = Arc::new(ToolPermissionManager::new(PolicyMode::default()));
    build_host_tools(&registry, Arc::new(executor), permissions)
}
