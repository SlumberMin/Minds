//! MTS tool manifests — ToolManifest definitions for host tools.
//!
//! Each tool is defined as a ToolManifest with metadata (name, description,
//! input schema, annotations) and registered with a NativeExecutor that holds
//! the implementation function.

use serde_json::json;

use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};

/// WebFetch tool — fetch and extract readable content from a URL.
pub fn web_fetch_manifest() -> ToolManifest {
    ToolManifest {
        id: "web_fetch".into(),
        name: "WebFetch".into(),
        description:
            "Fetch and extract readable content from a URL. Use for reading documentation, \
			articles, or any web page. Optionally provide a prompt to extract specific information."
                .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Web,
        pack_id: None,
        input_schema: json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "The URL to fetch content from"
                },
                "prompt": {
                    "type": "string",
                    "description": "Optional: describe what information to extract from the page"
                }
            },
            "required": ["url"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "web_fetch".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 30_000,
            ..Default::default()
        },
    }
}

/// WebSearch tool — search the web for current information.
pub fn web_search_manifest() -> ToolManifest {
    ToolManifest {
        id: "web_search".into(),
        name: "WebSearch".into(),
        description: "Search the web for current information. Returns titles, snippets, and URLs. \
			Use for finding recent news, documentation, or answers that may not be in training data."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Web,
        pack_id: None,
        input_schema: json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "The search query (max 100 characters)"
                }
            },
            "required": ["query"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "web_search".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 15_000,
            ..Default::default()
        },
    }
}

/// NotebookEdit tool — replace the contents of a specific cell in a Jupyter notebook.
pub fn notebook_edit_manifest() -> ToolManifest {
    ToolManifest {
        id: "notebook_edit".into(),
        name: "NotebookEdit".into(),
        description: "Replace the contents of a specific cell in a Jupyter notebook. Can insert \
			new cells, delete existing cells, or replace cell content with new source code or markdown."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({
            "type": "object",
            "properties": {
                "notebook_path": {
                    "type": "string",
                    "description": "The absolute path to the Jupyter notebook file to edit"
                },
                "cell_id": {
                    "type": "string",
                    "description": "The ID of the cell to edit (as shown in the Read output), or a 0-indexed cell-N format"
                },
                "new_source": {
                    "type": "string",
                    "description": "The new source for the cell"
                },
                "cell_type": {
                    "type": "string",
                    "enum": ["code", "markdown"],
                    "description": "The type of the cell (code or markdown). If not specified, it defaults to the current cell type."
                },
                "edit_mode": {
                    "type": "string",
                    "enum": ["replace", "insert", "delete"],
                    "description": "The type of edit to make. Defaults to 'replace'."
                }
            },
            "required": ["notebook_path"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "notebook_edit".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 10_000,
            ..Default::default()
        },
    }
}

/// RepoMap tool — rendered repository structure (symbols + references)
/// within a token budget, ranked by PageRank with optional focus files.
pub fn repo_map_manifest() -> ToolManifest {
    ToolManifest {
        id: "repo_map".into(),
        name: "RepoMap".into(),
        description: "Render a token-budgeted map of the workspace: files with their \
			defined symbols (name, kind, line), ranked by reference importance. \
			Use before exploring an unfamiliar codebase instead of reading many files. \
			Optional focus files rank higher; token_budget defaults to 1000."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({
            "type": "object",
            "properties": {
                "focus": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional workspace-relative files to prioritize"
                },
                "token_budget": {
                    "type": "integer",
                    "description": "Approximate token budget for the rendered map (default 1000)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "repo_map".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 30_000,
            ..Default::default()
        },
    }
}
