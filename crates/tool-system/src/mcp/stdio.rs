use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use super::{McpClient, McpToolDefinition, ToolError, apply_filtered_env};
use serde_json::{Value, json};

/// MCP server client over stdio JSON-RPC 2.0.
///
/// Spawns a child process and communicates via line-delimited JSON-RPC on
/// stdin/stdout. This is the standard MCP transport for local servers.
pub struct StdioMcpClient {
    name: String,
    stdin: Mutex<std::process::ChildStdin>,
    /// Response lines from the dedicated reader thread. Requests are
    /// serialized by `call_lock`, so lines arrive in response order.
    lines: Mutex<std::sync::mpsc::Receiver<String>>,
    call_lock: Mutex<u64>,
    timeout: Duration,
    /// Job Object keeps the child's whole process tree in one kill group.
    _job: minds_process_job::ProcessJob,
    /// Drain threads exit on EOF when the process tree closes.
    _reader: std::thread::JoinHandle<()>,
    _stderr_drain: std::thread::JoinHandle<()>,
    /// The child itself, kept for its Job Object lifetime; stdin/stdout were
    /// moved out at spawn.
    child: Child,
}

/// How long a single MCP request may wait for its response.
const MCP_RESPONSE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

impl StdioMcpClient {
    /// Spawn an MCP server process and initialize the connection.
    ///
    /// The `command` is the server binary (e.g. "node", "python"), and `args`
    /// are its arguments (e.g. ["server.js"]). The child process is expected
    /// to speak JSON-RPC 2.0 over newline-delimited JSON on stdin/stdout.
    pub fn spawn(name: &str, command: &str, args: &[&str]) -> Result<Self, ToolError> {
        Self::spawn_with(name, command, args, &BTreeMap::new(), None, None)
    }

    pub fn spawn_with(
        name: &str,
        command: &str,
        args: &[&str],
        env: &BTreeMap<String, String>,
        cwd: Option<&Path>,
        timeout: Option<Duration>,
    ) -> Result<Self, ToolError> {
        let mut process = Command::new(command);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            process.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        if let Some(cwd) = cwd {
            process.current_dir(cwd);
        }
        process
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_filtered_env(&mut process);
        // Only explicitly configured entries may supplement the filtered environment.
        process.envs(env);
        let job = minds_process_job::ProcessJob::new()
            .map_err(|e| ToolError::Executor(format!("failed to create job for {name}: {e}")))?;
        let mut child = process
            .spawn()
            .map_err(|e| ToolError::Executor(format!("failed to spawn MCP server {name}: {e}")))?;
        if let Err(e) = job.assign(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ToolError::Executor(format!(
                "failed to assign {name} to job: {e}"
            )));
        }

        // Dedicated reader thread owns stdout for the client's whole life:
        // buffering survives across calls (a per-call BufReader would drop
        // bytes it had already read past the first line), and recv_timeout
        // bounds every read so a silent server cannot deadlock its callers.
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ToolError::Executor("stdin not available".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ToolError::Executor("stdout not available".into()))?;
        let (line_tx, line_rx) = std::sync::mpsc::channel::<String>();
        let reader = std::thread::spawn(move || {
            let mut buffered = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match buffered.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if line_tx.send(line.clone()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        // stderr is drained and discarded: an unread pipe fills at 64 KiB
        // and then blocks the server mid-response.
        let mut stderr_pipe = child.stderr.take();
        let stderr_drain = std::thread::spawn(move || {
            if let Some(mut pipe) = stderr_pipe.take() {
                let mut sink = [0u8; 4096];
                loop {
                    match pipe.read(&mut sink) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
            }
        });

        let client = Self {
            name: name.to_string(),
            stdin: Mutex::new(stdin),
            lines: Mutex::new(line_rx),
            call_lock: Mutex::new(0),
            timeout: timeout
                .filter(|t| !t.is_zero())
                .unwrap_or(MCP_RESPONSE_TIMEOUT),
            _job: job,
            _reader: reader,
            _stderr_drain: stderr_drain,
            child,
        };

        client.initialize()?;
        Ok(client)
    }

    fn initialize(&self) -> Result<(), ToolError> {
        self.call_raw(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "minds", "version": "0.1.0" }
            }),
        )?;
        // Send initialized notification (no response expected)
        self.send_notification("notifications/initialized", json!({}))?;
        Ok(())
    }

    fn send_notification(&self, method: &str, params: Value) -> Result<(), ToolError> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        self.write(&msg)
    }

    fn write(&self, msg: &Value) -> Result<(), ToolError> {
        let mut stdin = self
            .stdin
            .lock()
            .map_err(|e| ToolError::Executor(format!("{e}")))?;
        let line = serde_json::to_string(msg)
            .map_err(|e| ToolError::Executor(format!("serialize: {e}")))?;
        writeln!(stdin, "{line}").map_err(|e| ToolError::Executor(format!("write: {e}")))?;
        stdin
            .flush()
            .map_err(|e| ToolError::Executor(format!("flush: {e}")))?;
        Ok(())
    }

    fn call_raw(&self, method: &str, params: Value) -> Result<Value, ToolError> {
        // Never let a late response from a timed-out call answer the next one.
        let mut id = self
            .call_lock
            .lock()
            .map_err(|e| ToolError::Executor(e.to_string()))?;
        *id += 1;
        self.write(&json!({"jsonrpc":"2.0","id": *id, "method": method,"params":params}))?;

        let lines = self
            .lines
            .lock()
            .map_err(|e| ToolError::Executor(format!("{e}")))?;
        let deadline = std::time::Instant::now() + self.timeout;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let timeout = || ToolError::TimedOut(self.timeout.as_millis() as u64);
            if remaining.is_zero() {
                return Err(timeout());
            }
            let response_line = lines.recv_timeout(remaining).map_err(|e| match e {
                std::sync::mpsc::RecvTimeoutError::Timeout => timeout(),
                _ => ToolError::Executor(format!("read from MCP server {}: {e}", self.name)),
            })?;
            let mut value: Value = serde_json::from_str(&response_line)
                .map_err(|e| ToolError::Executor(format!("parse response: {e}")))?;
            if value["id"].as_u64() != Some(*id) || value.get("method").is_some() {
                continue;
            }
            if value["jsonrpc"] != "2.0"
                || value.get("error").is_some()
                || !value["result"].is_object()
            {
                return Err(ToolError::Executor(format!(
                    "MCP server {} failed: {method}",
                    self.name
                )));
            }
            return Ok(value["result"].take());
        }
    }
}

impl McpClient for StdioMcpClient {
    fn list_tools(&self) -> Result<Vec<McpToolDefinition>, ToolError> {
        let mut result = self.call_raw("tools/list", json!({}))?;
        let tools: Vec<McpToolDefinition> = serde_json::from_value(result["tools"].take())
            .map_err(|_| ToolError::Executor("invalid tools list response".into()))?;
        if tools.iter().any(|tool| {
            tool.name.trim().is_empty()
                || tool
                    .input_schema
                    .as_ref()
                    .is_some_and(|schema| !schema.is_object())
        }) {
            return Err(ToolError::Executor("invalid MCP tool definition".into()));
        }
        Ok(tools)
    }

    fn call_tool(&self, name: &str, args: Value) -> Result<Value, ToolError> {
        let result = self.call_raw("tools/call", json!({ "name": name, "arguments": args }))?;
        if !result["content"].is_array() || result.get("isError").is_some_and(|v| !v.is_boolean()) {
            return Err(ToolError::Executor("invalid MCP tool response".into()));
        }
        Ok(result)
    }

    fn server_name(&self) -> &str {
        &self.name
    }
}

impl Drop for StdioMcpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
