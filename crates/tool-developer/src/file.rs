//! File tools — file information and inspection.

use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// file_info tool manifest.
pub fn file_info_manifest() -> ToolManifest {
    ToolManifest {
        id: "file_info".into(),
        name: "file_info".into(),
        description: "Get detailed information about a file: size, permissions, timestamps, \
			and optional SHA-256 hash."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file"
                },
                "compute_hash": {
                    "type": "boolean",
                    "description": "Compute SHA-256 hash (default: false)"
                }
            },
            "required": ["path"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "file_info".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 10_000,
            ..Default::default()
        },
    }
}

/// file_info implementation.
pub fn file_info_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let path_str = args.get("path").and_then(|v| v.as_str()).ok_or_else(|| {
        ToolError::ValidationFailed(vec!["missing required argument: path".into()])
    })?;

    let compute_hash = args
        .get("compute_hash")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // Resolve path relative to workspace if not absolute
    let path = if Path::new(path_str).is_absolute() {
        Path::new(path_str).to_path_buf()
    } else if let Some(workspace) = &ctx.workspace {
        workspace.join(path_str)
    } else {
        Path::new(path_str).to_path_buf()
    };

    if !path.exists() {
        return Ok(ToolResult::error(
            format!("file not found: {}", path.display()),
            "not_found",
            0,
        ));
    }

    let metadata = path
        .metadata()
        .map_err(|e| ToolError::Executor(format!("failed to read metadata: {e}")))?;

    let modified = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());

    let created = metadata
        .created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());

    let hash = if compute_hash && path.is_file() {
        let content = std::fs::read(&path)
            .map_err(|e| ToolError::Executor(format!("failed to read file: {e}")))?;
        let mut hasher = Sha256::new();
        hasher.update(&content);
        let result = hasher.finalize();
        Some(format!("{:x}", result))
    } else {
        None
    };

    let mut output = json!({
        "path": path.to_string_lossy(),
        "size": metadata.len(),
        "is_file": metadata.is_file(),
        "is_dir": metadata.is_dir(),
        "readable": true,
        "writable": !metadata.permissions().readonly(),
    });

    if let Some(m) = modified {
        output["modified_at"] = json!(m);
    }
    if let Some(c) = created {
        output["created_at"] = json!(c);
    }
    if let Some(h) = hash {
        output["sha256"] = json!(h);
    }

    Ok(ToolResult::json(output, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_info_manifest_is_valid() {
        let manifest = file_info_manifest();
        assert_eq!(manifest.id, "file_info");
        assert!(manifest.annotations.read_only_hint);
    }
}
