//! Script executor — run tools implemented in external scripting languages.
//!
//! Supports PowerShell, Python, and Node.js scripts. Scripts receive arguments
//! as JSON on stdin and return results as JSON on stdout. This allows extending
//! MTS with quick scripts without recompiling the host.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
        ctx: &ExecutionContext,
        max_output: usize,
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

        let mut process = Command::new(&program);
        process
            .args(&script_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::mcp::apply_filtered_env(&mut process);
        let mut child = process
            .spawn()
            .map_err(|e| ToolError::Executor(format!("failed to spawn {program}: {e}")))?;

        // Job Object: killing the child also kills everything it spawned.
        let job = minds_process_job::ProcessJob::new()
            .map_err(|e| ToolError::Executor(format!("failed to create job for {program}: {e}")))?;
        job.assign(&child)
            .map_err(|e| ToolError::Executor(format!("failed to assign {program} to job: {e}")))?;

        // Write arguments to stdin on a separate thread: a script that
        // floods stdout before reading stdin would deadlock a sequential
        // write-then-read against full pipe buffers.
        let stdin_thread = child.stdin.take().map(|mut stdin| {
            let args_json = serde_json::to_string(args).unwrap_or_default();
            std::thread::spawn(move || stdin.write_all(args_json.as_bytes()))
        });

        // Drain both pipes on their own threads so a chatty script cannot
        // block on a full pipe while we wait for the deadline.
        let out_reader = spawn_reader(child.stdout.take(), max_output);
        let err_reader = spawn_reader(child.stderr.take(), max_output);

        // Real timeout (S5): poll until the deadline, then kill and reap.
        let deadline = Instant::now() + ctx.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() >= deadline || ctx.cancel.is_cancelled() => {
                    let _ = child.kill();
                    let _ = child.wait();
                    if ctx.cancel.is_cancelled() {
                        return Err(ToolError::Cancelled);
                    }
                    return Err(ToolError::TimedOut(ctx.timeout.as_millis() as u64));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => {
                    let _ = child.kill();
                    return Err(ToolError::Executor(format!(
                        "failed to wait for {program}: {e}"
                    )));
                }
            }
        };
        if let Some(writer) = stdin_thread
            && let Ok(Err(error)) = writer.join()
            && status.success()
        {
            return Err(ToolError::Executor(format!(
                "failed to write arguments to {program}: {error}"
            )));
        }
        let output = std::process::Output {
            status,
            stdout: out_reader.join().unwrap_or_default(),
            stderr: err_reader.join().unwrap_or_default(),
        };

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
                Self::run_script(*runtime, entry, &args, ctx, tool.execution.max_output_bytes)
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

/// Read a pipe to the end, keeping at most `limit` bytes (S5 truncation).
/// The rest is still drained so the child never blocks on a full pipe.
fn spawn_reader<R: Read + Send + 'static>(
    pipe: Option<R>,
    limit: usize,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let Some(mut pipe) = pipe else { return kept };
        let mut buf = [0u8; 8192];
        let mut truncated = false;
        while let Ok(n) = pipe.read(&mut buf) {
            if n == 0 {
                break;
            }
            let room = limit.saturating_sub(kept.len());
            kept.extend_from_slice(&buf[..n.min(room)]);
            truncated |= n > room;
        }
        if truncated {
            kept.extend_from_slice(b"\n[output truncated]");
        }
        kept
    })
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

    /// Fault injection (S5): a script that sleeps far past its timeout is
    /// killed and reaped, and the call reports TimedOut promptly.
    #[cfg(windows)]
    #[test]
    fn a_long_sleep_is_killed_at_the_timeout() {
        let tool = ToolManifest {
            id: "sleepy".into(),
            name: "sleepy".into(),
            description: "sleeps".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Script {
                runtime: ScriptRuntime::PowerShell,
                entry: "Start-Sleep -Seconds 999".into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        };
        let ctx = ExecutionContext::new("t".into()).with_timeout(Duration::from_secs(2));
        let start = Instant::now();
        let result = ScriptExecutor::new().execute(&tool, json!({}), &ctx);
        assert!(
            matches!(result, Err(ToolError::TimedOut(2000))),
            "{result:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn a_reader_truncates_past_the_limit() {
        let data: &[u8] = &[b'x'; 100];
        let kept = spawn_reader(Some(data), 10).join().unwrap();
        assert!(kept.starts_with(&[b'x'; 10]));
        assert!(kept.ends_with(b"[output truncated]"));
    }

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
