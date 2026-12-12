//! MTS function registrations — register tool implementations with NativeExecutor.
//!
//! Each tool's implementation is registered as a native function that receives
//! JSON args and an ExecutionContext, returning a ToolResult.

use serde_json::{Value, json};

use minds_tool_system::executor::{NativeExecutor, ToolError};
use minds_tool_system::result::ToolResult;

use crate::notebook;
use crate::web;

/// Register all host tool functions with the executor.
pub fn register_all(executor: &mut NativeExecutor) {
    executor.register("web_fetch", web_fetch_fn);
    executor.register("web_search", web_search_fn);
    executor.register("notebook_edit", notebook_edit_fn);
    executor.register("repo_map", repo_map_fn);
}

/// RepoMap implementation: build the structural index for the workspace
/// (execution context) and render it within the requested budget.
fn repo_map_fn(
    args: Value,
    ctx: &minds_tool_system::executor::ExecutionContext,
) -> Result<ToolResult, ToolError> {
    let root = ctx
        .workspace
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| ToolError::ValidationFailed(vec!["no workspace available".into()]))?;
    let focus: Vec<std::path::PathBuf> =
        args.get("focus")
            .and_then(|v| v.as_array())
            .map_or_else(Vec::new, |items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(std::path::PathBuf::from))
                    .collect()
            });
    let budget = args
        .get("token_budget")
        .and_then(|v| v.as_u64())
        .unwrap_or(1000) as usize;
    let index = minds_code_intel::StructuralIndex::build(&root);
    let rendered = index.render_map(&focus, budget.clamp(100, 8000));
    if rendered.is_empty() {
        return Ok(ToolResult::error(
            "仓库结构图为空：未在工作区找到支持语言的符号定义。",
            "empty_repo_map",
            0,
        ));
    }
    Ok(ToolResult::text(rendered, 0))
}

/// WebFetch implementation.
fn web_fetch_fn(
    args: Value,
    _ctx: &minds_tool_system::executor::ExecutionContext,
) -> Result<ToolResult, ToolError> {
    let url = args.get("url").and_then(|v| v.as_str()).ok_or_else(|| {
        ToolError::ValidationFailed(vec!["missing required argument: url".into()])
    })?;
    let prompt = args.get("prompt").and_then(|v| v.as_str());

    // Run the async fetch on the tokio runtime.
    let result = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(web::fetch_url(url, prompt))
    });

    match result {
        Ok(content) => Ok(ToolResult::text(content, 0)),
        Err(err) => Ok(ToolResult::error(
            format!("Error fetching URL: {err}"),
            "fetch_failed",
            0,
        )),
    }
}

/// WebSearch implementation.
fn web_search_fn(
    args: Value,
    _ctx: &minds_tool_system::executor::ExecutionContext,
) -> Result<ToolResult, ToolError> {
    let query = args.get("query").and_then(|v| v.as_str()).ok_or_else(|| {
        ToolError::ValidationFailed(vec!["missing required argument: query".into()])
    })?;

    // Placeholder: real implementation would call a search API.
    let results = json!({
        "query": query,
        "results": [
            {
                "title": format!("Search results for: {query}"),
                "snippet": "Web search is not yet configured. Set up a search API key to enable this tool.",
                "url": "https://example.com"
            }
        ]
    });

    Ok(ToolResult::json(results, 0))
}

/// NotebookEdit implementation.
fn notebook_edit_fn(
    args: Value,
    ctx: &minds_tool_system::executor::ExecutionContext,
) -> Result<ToolResult, ToolError> {
    let notebook_path = args
        .get("notebook_path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            ToolError::ValidationFailed(vec!["missing required argument: notebook_path".into()])
        })?;

    let cell_id = args.get("cell_id").and_then(|v| v.as_str());
    let new_source = args
        .get("new_source")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let cell_type = args.get("cell_type").and_then(|v| v.as_str());
    let edit_mode = args
        .get("edit_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("replace");

    let resolved = minds_tool_system::executor::resolve_workspace_path(ctx, notebook_path)?;
    let resolved_str = resolved.display().to_string();
    let result = notebook::edit_notebook(&resolved_str, cell_id, new_source, edit_mode, cell_type);

    match result {
        Ok(message) => Ok(ToolResult::text(message, 0)),
        Err(err) => Ok(ToolResult::error(err, "notebook_edit_failed", 0)),
    }
}
