//! Build tools — run tests and type checks.

use serde_json::{Value, json};
use tokio::process::Command;

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// run_tests tool manifest.
pub fn run_tests_manifest() -> ToolManifest {
    ToolManifest {
        id: "run_tests".into(),
        name: "run_tests".into(),
        description: "Run tests for a project. Supports cargo (Rust), npm/bun (JS/TS), and pytest \
			(Python). Detects project type automatically or use the explicit type parameter."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "cwd": {
                    "type": "string",
                    "description": "Working directory (defaults to workspace)"
                },
                "type": {
                    "type": "string",
                    "enum": ["auto", "cargo", "npm", "bun", "pytest"],
                    "description": "Project type (default: auto-detect)"
                },
                "filter": {
                    "type": "string",
                    "description": "Filter tests by name pattern"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "run_tests".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 300_000,
            ..Default::default()
        },
    }
}

/// check_types tool manifest.
pub fn check_types_manifest() -> ToolManifest {
    ToolManifest {
        id: "check_types".into(),
        name: "check_types".into(),
        description:
            "Run type checking for a project. Supports cargo check (Rust), tsc (TypeScript), \
			and mypy/pyright (Python). Detects project type automatically."
                .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "cwd": {
                    "type": "string",
                    "description": "Working directory (defaults to workspace)"
                },
                "type": {
                    "type": "string",
                    "enum": ["auto", "cargo", "tsc", "mypy", "pyright"],
                    "description": "Project type (default: auto-detect)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "check_types".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 120_000,
            ..Default::default()
        },
    }
}

/// run_tests implementation.
pub fn run_tests_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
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

    let project_type = args.get("type").and_then(|v| v.as_str()).unwrap_or("auto");

    let filter = args.get("filter").and_then(|v| v.as_str());

    let resolved = if project_type == "auto" {
        detect_project_type(&cwd)
    } else {
        project_type.to_string()
    };

    let (cmd, cmd_args) = match resolved.as_str() {
        "cargo" => {
            let mut args = vec!["test".to_string()];
            if let Some(f) = filter {
                args.push("--".to_string());
                args.push(f.to_string());
            }
            ("cargo", args)
        }
        "npm" => {
            let mut args = vec!["test".to_string()];
            if let Some(f) = filter {
                args.push("--".to_string());
                args.push("-t".to_string());
                args.push(f.to_string());
            }
            ("npm", args)
        }
        "bun" => {
            let mut args = vec!["test".to_string()];
            if let Some(f) = filter {
                args.push(f.to_string());
            }
            ("bun", args)
        }
        "pytest" => {
            let mut args = Vec::new();
            if let Some(f) = filter {
                args.push("-k".to_string());
                args.push(f.to_string());
            }
            ("pytest", args)
        }
        _ => {
            return Ok(ToolResult::error(
                format!("unknown project type: {resolved}"),
                "unknown_type",
                0,
            ));
        }
    };

    let output = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            tokio::time::timeout(ctx.timeout, async {
                Command::new(cmd)
                    .args(&cmd_args)
                    .current_dir(&cwd)
                    .kill_on_drop(true)
                    .output()
                    .await
            })
            .await
        })
    })
    .map_err(|e| ToolError::Executor(format!("failed to run {cmd}: {e}")))?
    .map_err(|_| ToolError::TimedOut(ctx.timeout.as_millis() as u64))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    let result = json!({
        "success": output.status.success(),
        "exit_code": output.status.code(),
        "stdout": stdout,
        "stderr": stderr
    });

    Ok(ToolResult::json(result, 0))
}

/// check_types implementation.
pub fn check_types_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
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

    let project_type = args.get("type").and_then(|v| v.as_str()).unwrap_or("auto");

    let resolved = if project_type == "auto" {
        detect_project_type(&cwd)
    } else {
        project_type.to_string()
    };

    let (cmd, cmd_args) = match resolved.as_str() {
        "cargo" => ("cargo", vec!["check".to_string()]),
        "tsc" => ("npx", vec!["tsc".to_string(), "--noEmit".to_string()]),
        "mypy" => ("mypy", vec![".".to_string()]),
        "pyright" => ("pyright", vec![]),
        _ => {
            return Ok(ToolResult::error(
                format!("unknown project type for type checking: {resolved}"),
                "unknown_type",
                0,
            ));
        }
    };

    let output = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            tokio::time::timeout(ctx.timeout, async {
                Command::new(cmd)
                    .args(&cmd_args)
                    .current_dir(&cwd)
                    .kill_on_drop(true)
                    .output()
                    .await
            })
            .await
        })
    })
    .map_err(|e| ToolError::Executor(format!("failed to run {cmd}: {e}")))?
    .map_err(|_| ToolError::TimedOut(ctx.timeout.as_millis() as u64))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    let result = json!({
        "success": output.status.success(),
        "exit_code": output.status.code(),
        "stdout": stdout,
        "stderr": stderr
    });

    Ok(ToolResult::json(result, 0))
}

/// Detect project type from files in the directory.
fn detect_project_type(cwd: &str) -> String {
    let path = std::path::Path::new(cwd);
    if path.join("Cargo.toml").exists() {
        return "cargo".to_string();
    }
    if path.join("bun.lockb").exists() || path.join("bun.lock").exists() {
        return "bun".to_string();
    }
    if path.join("package.json").exists() {
        if path.join("tsconfig.json").exists() {
            return "tsc".to_string();
        }
        return "npm".to_string();
    }
    if path.join("pytest.ini").exists()
        || path.join("pyproject.toml").exists()
        || path.join("setup.py").exists()
    {
        return "pytest".to_string();
    }
    "unknown".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_tests_manifest_is_valid() {
        let manifest = run_tests_manifest();
        assert_eq!(manifest.id, "run_tests");
        assert!(!manifest.annotations.read_only_hint); // runs project scripts: must not auto-approve
    }

    #[test]
    fn check_types_manifest_is_valid() {
        let manifest = check_types_manifest();
        assert_eq!(manifest.id, "check_types");
        assert!(!manifest.annotations.read_only_hint); // runs project scripts: must not auto-approve
    }

    #[test]
    fn detect_project_type_finds_cargo() {
        let temp = std::env::temp_dir().join("mts_test_cargo");
        let _ = std::fs::create_dir_all(&temp);
        let _ = std::fs::write(temp.join("Cargo.toml"), "[package]");
        assert_eq!(detect_project_type(temp.to_str().unwrap()), "cargo");
        let _ = std::fs::remove_dir_all(&temp);
    }
}
