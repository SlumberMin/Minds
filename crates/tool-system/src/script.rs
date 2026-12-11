//! Script executor — run tools implemented in external scripting languages.
//!
//! Supports PowerShell, Python, and Node.js scripts. Scripts receive arguments
//! as JSON on stdin and return results as JSON on stdout. This allows extending
//! MTS with quick scripts without recompiling the host.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::{ScriptRuntime, ToolManifest};
use crate::result::ToolResult;

/// Executes tools implemented as external scripts.
///
/// The script receives the tool arguments as JSON on stdin and must return a
/// JSON object on stdout with the following structure:
///
/// ```json
/// {
///   "status": "success" | "error",
///   "content": "result text or JSON",
///   "error_code": "optional error code"
/// }
/// ```
pub struct ScriptExecutor;

impl ScriptExecutor {
    pub fn new() -> Self {
        Self
    }

    fn run_script(
        runtime: ScriptRuntime,
        entry: &str,
        args: &Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let (program, script_args) = match runtime {
            ScriptRuntime::PowerShell => {
                let mut cmd_args = vec!["-NoProfile".to_string(), "-NonInteractive".to_string()];
                if entry.ends_with(".ps1") {
                    cmd_args.push("-File".to_string());
                    cmd_args.push(entry.to_string());
                } else {
                    cmd_args.push("-Command".to_string());
                    cmd_args.push(entry.to_string());
                }
                ("powershell.exe".to_string(), cmd_args)
            }
            ScriptRuntime::Python => {
                let program = if cfg!(windows) {
                    "python.exe".to_string()
                } else {
                    "python3".to_string()
                };
                let cmd_args = if entry.ends_with(".py") {
                    vec![entry.to_string()]
                } else {
                    vec!["-c".to_string(), entry.to_string()]
                };
                (program, cmd_args)
            }
            ScriptRuntime::NodeJs => {
                let program = "node.exe".to_string();
                let cmd_args = if entry.ends_with(".js") || entry.ends_with(".mjs") {
                    vec![entry.to_string()]
                } else {
                    vec!["-e".to_string(), entry.to_string()]
                };
                (program, cmd_args)
            }
        };

        let mut child = Command::new(&program)
            .args(&script_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::Executor(format!("failed to spawn {program}: {e}")))?;

        // Write arguments to stdin
        if let Some(mut stdin) = child.stdin.take() {
            let args_json = serde_json::to_string(args).unwrap_or_default();
            let _ = stdin.write_all(args_json.as_bytes());
        }

        let output = child
            .wait_with_output()
            .map_err(|e| ToolError::Executor(format!("failed to wait for {program}: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ToolError::Executor(format!("script failed: {stderr}")));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);

        // Try to parse as structured result
        if let Ok(result) = serde_json::from_str::<ScriptOutput>(&stdout) {
            match result.status.as_str() {
                "success" => Ok(ToolResult::text(result.content.unwrap_or_default(), 0)),
                "error" => Ok(ToolResult::error(
                    result.content.unwrap_or_else(|| "unknown error".into()),
                    result.error_code.unwrap_or_else(|| "script_error".into()),
                    0,
                )),
                _ => Ok(ToolResult::text(stdout.to_string(), 0)),
            }
        } else {
            // Treat as plain text output
            Ok(ToolResult::text(stdout.to_string(), 0))
        }
    }
}

impl Default for ScriptExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolExecutor for ScriptExecutor {
    fn execute(
        &self,
        tool: &ToolManifest,
        args: Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        match &tool.executor {
            crate::manifest::ExecutorRef::Script { runtime, entry } => {
                Self::run_script(*runtime, entry, &args, ctx)
            }
            _ => Err(ToolError::Executor(format!(
                "tool {} is not a script tool",
                tool.id
            ))),
        }
    }

    fn name(&self) -> &str {
        "script"
    }
}

/// Expected output format from scripts.
#[derive(Debug, serde::Deserialize)]
struct ScriptOutput {
    status: String,
    content: Option<String>,
    error_code: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
    use serde_json::json;

    #[test]
    fn script_executor_name() {
        let executor = ScriptExecutor::new();
        assert_eq!(executor.name(), "script");
    }

    #[test]
    fn non_script_tool_returns_error() {
        let executor = ScriptExecutor::new();
        let tool = ToolManifest {
            id: "test".into(),
            name: "test".into(),
            description: "test".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: "test".into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        };
        let ctx = ExecutionContext::new("test".into());
        let result = executor.execute(&tool, json!({}), &ctx);
        assert!(result.is_err());
    }
}
