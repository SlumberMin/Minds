//! Host-provided tools for the OMP runtime.
//!
//! These tools extend OMP's built-in set with capabilities the host can provide
//! directly: web fetching, notebook editing, developer and desktop tools. The
//! runtime calls them back via `host_tool_call`.
//!
//! This crate no longer builds a registry or permission manager of its own
//! (ADR-0017): the app assembles one [`ToolGateway`] and hands it in, so the
//! tools page and the agent share every rule.

use std::sync::Arc;

use omp_rpc::HostTool;

mod functions;
mod manifests;
mod notebook;
mod web;

use minds_tool_system::executor::NativeExecutor;
use minds_tool_system::permission::{PolicyMode, ToolPermissionManager};
use minds_tool_system::registry::ToolRegistry;

pub use minds_tool_system::gateway::{SharedGateway, ToolGateway};
pub use minds_tool_system::omp_bridge::{SessionCell, WorkspaceCell};

/// Register every host tool's manifest and implementation.
pub fn register_all(registry: &mut ToolRegistry, executor: &mut NativeExecutor) {
    registry.register(manifests::web_fetch_manifest());
    registry.register(manifests::web_search_manifest());
    registry.register(manifests::notebook_edit_manifest());
    registry.register(manifests::repo_map_manifest());
    functions::register_all(executor);
    minds_tool_developer::register(registry, executor);
    minds_tool_desktop::register(registry, executor);
}

/// A gateway over the native host tools only, for callers without an app
/// assembly (tests, live harnesses). The app passes its own instead.
pub fn standalone_gateway() -> SharedGateway {
    let mut registry = ToolRegistry::new();
    let mut executor = NativeExecutor::new();
    register_all(&mut registry, &mut executor);
    SharedGateway(Arc::new(ToolGateway::new(
        registry,
        Arc::new(executor),
        ToolPermissionManager::new(PolicyMode::default()),
    )))
}

/// The HostTools for the given gateway; calls are recorded under `session`
/// and confined to `workspace` when it is set.
pub fn build_tools(
    gateway: &SharedGateway,
    session: SessionCell,
    workspace: WorkspaceCell,
) -> Vec<HostTool> {
    minds_tool_system::omp_bridge::build_host_tools(&gateway.0, session, workspace)
}
