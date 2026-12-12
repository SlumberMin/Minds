//! Git tools — git status and git diff via CLI.

use serde_json::{Value, json};
use tokio::process::Command;

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// git_status tool manifest.
pub fn git_status_manifest() -> ToolManifest {
    ToolManifest {
        id: "git_status".into(),
        name: "git_status".into(),
        description: "Show the working tree status. Displays changed files, staged changes, \
			and untracked files in the current git repository."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "cwd": {
                    "type": "string",
                    "description": "Working directory (defaults to current directory)"
                },
                "porcelain": {
                    "type": "boolean",
                    "description": "Use porcelain format (machine-readable). Default: true"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "git_status".into(),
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

/// git_diff tool manifest.
pub fn git_diff_manifest() -> ToolManifest {
    ToolManifest {
        id: "git_diff".into(),
        name: "git_diff".into(),
        description: "Show changes between commits, working tree, or index. Displays line-by-line \
			diffs for modified files."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "cwd": {
                    "type": "string",
                    "description": "Working directory (defaults to current directory)"
                },
                "staged": {
                    "type": "boolean",
                    "description": "Show staged changes (default: false)"
                },
                "file": {
                    "type": "string",
                    "description": "Specific file to diff (optional)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "git_diff".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 15_000,
            ..Default::default()
        },
    }
}

/// git_status implementation.
pub fn git_status_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            ctx.workspace
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| ".".to_string());

    let porcelain = args
        .get("porcelain")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let mut cmd_args = vec!["status".to_string()];
    if porcelain {
        cmd_args.push("--porcelain".to_string());
    }

    let output = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            tokio::time::timeout(ctx.timeout, async {
                Command::new("git")
                    .args(&cmd_args)
                    .current_dir(&cwd)
                    .kill_on_drop(true)
                    .output()
                    .await
            })
            .await
        })
    })
    .map_err(|e| ToolError::Executor(format!("failed to run git: {e}")))?
    .map_err(|_| ToolError::TimedOut(ctx.timeout.as_millis() as u64))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(ToolResult::error(
            format!("git status failed: {stderr}"),
            "git_error",
            0,
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(ToolResult::text(stdout.to_string(), 0))
}

/// git_diff implementation.
pub fn git_diff_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            ctx.workspace
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| ".".to_string());

    let staged = args
        .get("staged")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let file = args.get("file").and_then(|v| v.as_str());

    let mut cmd_args = vec!["diff".to_string()];
    if staged {
        cmd_args.push("--staged".to_string());
    }
    if let Some(f) = file {
        cmd_args.push("--".to_string());
        cmd_args.push(f.to_string());
    }

    let output = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            tokio::time::timeout(ctx.timeout, async {
                Command::new("git")
                    .args(&cmd_args)
                    .current_dir(&cwd)
                    .kill_on_drop(true)
                    .output()
                    .await
            })
            .await
        })
    })
    .map_err(|e| ToolError::Executor(format!("failed to run git: {e}")))?
    .map_err(|_| ToolError::TimedOut(ctx.timeout.as_millis() as u64))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(ToolResult::error(
            format!("git diff failed: {stderr}"),
            "git_error",
            0,
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(ToolResult::text(stdout.to_string(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_status_manifest_is_valid() {
        let manifest = git_status_manifest();
        assert_eq!(manifest.id, "git_status");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn git_diff_manifest_is_valid() {
        let manifest = git_diff_manifest();
        assert_eq!(manifest.id, "git_diff");
        assert!(manifest.annotations.read_only_hint);
    }
}
