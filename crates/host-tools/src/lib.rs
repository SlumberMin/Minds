//! Host-provided tools for the OMP runtime.
//!
//! These tools extend OMP's built-in set with capabilities the host can provide
//! directly: web fetching, notebook editing, and (future) image/video generation.
//! The runtime calls them back via `host_tool_call`, so they run on the host's
//! threads with full access to the network and the file system.

use omp_rpc::HostTool;
use serde_json::{Map, Value, json};

mod notebook;
mod web;

/// Build all host-provided tools.
///
/// Called once per session when the runtime connects. Each tool is a closure
/// that receives the JSON arguments and a context for sending updates.
pub fn build_tools() -> Vec<HostTool> {
    vec![
        web::web_fetch_tool(),
        web::web_search_tool(),
        notebook::notebook_edit_tool(),
    ]
}

/// Helper: extract a required string argument.
fn require_string(args: &Map<String, Value>, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_owned())
        .ok_or_else(|| format!("missing required argument: {key}"))
}

/// Helper: extract an optional string argument.
fn optional_string(args: &Map<String, Value>, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_owned())
}

/// Helper: build a JSON Schema object for a string parameter.
fn string_param(description: &str) -> Value {
    json!({
        "type": "string",
        "description": description
    })
}

/// Helper: build a JSON Schema object for an optional string parameter.
fn optional_string_param(description: &str) -> Value {
    json!({
        "type": "string",
        "description": description
    })
}
