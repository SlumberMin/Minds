//! MCP bridge — integrate MCP server tools into MTS.
//!
//! This module provides a bridge between MTS and MCP (Model Context Protocol)
//! servers. It discovers tools from MCP servers and wraps them as MTS tools,
//! allowing unified tool management across native, script, and MCP tools.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::{ExecutionPolicy, ExecutorRef, ToolAnnotations, ToolCategory, ToolManifest};
use crate::result::ToolResult;

/// Env var name fragments that mark a value as secret. Mirrors the canonical
/// list in `minds-runtime-omp`'s `security` module (which filters config
/// maps); this copy filters the *process* environment a spawned server or
/// script would otherwise inherit wholesale. Keep the two in sync.
const SECRET_ENV_PATTERNS: &[&str] = &[
    "SECRET",
    "PASSWORD",
    "PASSPHRASE",
    "PRIVATE_KEY",
    "PRIVATEKEY",
    "ACCESS_KEY",
    "API_KEY",
    "APIKEY",
    "TOKEN",
    "CREDENTIAL",
    "AUTH",
];

pub(crate) fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_ENV_PATTERNS
        .iter()
        .any(|pattern| upper.contains(pattern))
}

/// Spawn with a filtered environment: everything from the parent except
/// secret-shaped variables. Servers and scripts get PATH/HOME and friends,
/// but not the user's API keys by ambient inheritance.
pub(crate) fn apply_filtered_env(command: &mut Command) {
    command.env_clear();
    for (key, value) in std::env::vars_os() {
        if !is_secret_env_name(&key.to_string_lossy()) {
            command.env(&key, &value);
        }
    }
}

/// MCP tool definition (subset of MCP protocol).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolDefinition {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: Option<Value>,
}

/// MCP server client (simplified interface).
pub trait McpClient: Send + Sync {
    /// List available tools from the MCP server.
    fn list_tools(&self) -> Result<Vec<McpToolDefinition>, ToolError>;

    /// Call a tool on the MCP server.
    fn call_tool(&self, name: &str, args: Value) -> Result<Value, ToolError>;

    /// Server name for identification.
    fn server_name(&self) -> &str;
}

/// In-memory MCP client for testing.
pub struct MockMcpClient {
    name: String,
    tools: Vec<McpToolDefinition>,
    responses: Arc<Mutex<HashMap<String, Value>>>,
}

impl MockMcpClient {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            tools: Vec::new(),
            responses: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn add_tool(&mut self, tool: McpToolDefinition) {
        self.tools.push(tool);
    }

    pub fn set_response(&self, tool_name: &str, response: Value) {
        self.responses
            .lock()
            .unwrap()
            .insert(tool_name.to_string(), response);
    }
}

impl McpClient for MockMcpClient {
    fn list_tools(&self) -> Result<Vec<McpToolDefinition>, ToolError> {
        Ok(self.tools.clone())
    }

    fn call_tool(&self, name: &str, _args: Value) -> Result<Value, ToolError> {
        self.responses
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .ok_or_else(|| ToolError::NotFound(name.to_string()))
    }

    fn server_name(&self) -> &str {
        &self.name
    }
}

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
    call_lock: Mutex<()>,
    /// Job Object keeps the child's whole process tree in one kill group.
    _job: minds_process_job::ProcessJob,
    /// Drain threads: stdout reader + stderr sink. Kept so they are joined
    /// (not detached) when the client drops and the pipes close.
    _reader: std::thread::JoinHandle<()>,
    _stderr_drain: std::thread::JoinHandle<()>,
    /// The child itself, kept for its Job Object lifetime; stdin/stdout were
    /// moved out at spawn.
    _child: Child,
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
        let mut process = Command::new(command);
        process
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_filtered_env(&mut process);
        let child = process
            .spawn()
            .map_err(|e| ToolError::Executor(format!("failed to spawn MCP server {name}: {e}")))?;

        let job = minds_process_job::ProcessJob::new()
            .map_err(|e| ToolError::Executor(format!("failed to create job for {name}: {e}")))?;
        job.assign(&child)
            .map_err(|e| ToolError::Executor(format!("failed to assign {name} to job: {e}")))?;

        // Dedicated reader thread owns stdout for the client's whole life:
        // buffering survives across calls (a per-call BufReader would drop
        // bytes it had already read past the first line), and recv_timeout
        // bounds every read so a silent server cannot deadlock its callers.
        let mut child = child;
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

        let mut client = Self {
            name: name.to_string(),
            stdin: Mutex::new(stdin),
            lines: Mutex::new(line_rx),
            call_lock: Mutex::new(()),
            _job: job,
            _reader: reader,
            _stderr_drain: stderr_drain,
            _child: child,
        };

        client.initialize()?;
        Ok(client)
    }

    fn initialize(&mut self) -> Result<(), ToolError> {
        let result = self.call_raw(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "minds", "version": "0.1.0" }
            }),
        )?;
        if result.get("error").is_some() {
            return Err(ToolError::Executor(format!(
                "MCP server {} initialize failed: {}",
                self.name, result["error"]
            )));
        }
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
        let mut stdin = self
            .stdin
            .lock()
            .map_err(|e| ToolError::Executor(format!("{e}")))?;
        let line = serde_json::to_string(&msg)
            .map_err(|e| ToolError::Executor(format!("serialize: {e}")))?;
        writeln!(stdin, "{line}").map_err(|e| ToolError::Executor(format!("write: {e}")))?;
        stdin
            .flush()
            .map_err(|e| ToolError::Executor(format!("flush: {e}")))?;
        Ok(())
    }

    fn call_raw(&self, method: &str, params: Value) -> Result<Value, ToolError> {
        let msg = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });

        // Serialize request/response pairs: the reader thread delivers
        // lines in order, and this lock keeps one call in flight at a time.
        let _call_guard = self
            .call_lock
            .lock()
            .map_err(|e| ToolError::Executor(format!("{e}")))?;
        {
            let mut stdin = self
                .stdin
                .lock()
                .map_err(|e| ToolError::Executor(format!("{e}")))?;
            let line = serde_json::to_string(&msg)
                .map_err(|e| ToolError::Executor(format!("serialize: {e}")))?;
            writeln!(stdin, "{line}").map_err(|e| ToolError::Executor(format!("write: {e}")))?;
            stdin
                .flush()
                .map_err(|e| ToolError::Executor(format!("flush: {e}")))?;
        }

        let lines = self
            .lines
            .lock()
            .map_err(|e| ToolError::Executor(format!("{e}")))?;
        let deadline = std::time::Instant::now() + MCP_RESPONSE_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(ToolError::Executor(format!(
                    "MCP server {} timed out waiting for {method}",
                    self.name
                )));
            }
            let response_line = lines.recv_timeout(remaining).map_err(|e| {
                ToolError::Executor(format!("read from MCP server {}: {e}", self.name))
            })?;
            let value: Value = serde_json::from_str(&response_line)
                .map_err(|e| ToolError::Executor(format!("parse response: {e}")))?;
            // Skip notifications and stray frames; the response carries id 1.
            if value.get("id").and_then(Value::as_i64) == Some(1) || !value.get("method").is_some()
            {
                return Ok(value);
            }
        }
    }
}

impl McpClient for StdioMcpClient {
    fn list_tools(&self) -> Result<Vec<McpToolDefinition>, ToolError> {
        let response = self.call_raw("tools/list", json!({}))?;
        let tools = response
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(|t| t.as_array())
            .ok_or_else(|| ToolError::Executor("invalid tools list response".into()))?;

        tools
            .iter()
            .map(|t| {
                Ok(McpToolDefinition {
                    name: t
                        .get("name")
                        .and_then(|n| n.as_str())
                        .ok_or_else(|| ToolError::Executor("tool missing name".into()))?
                        .to_string(),
                    description: t
                        .get("description")
                        .and_then(|d| d.as_str())
                        .map(String::from),
                    input_schema: t.get("inputSchema").cloned(),
                })
            })
            .collect()
    }

    fn call_tool(&self, name: &str, args: Value) -> Result<Value, ToolError> {
        let response = self.call_raw("tools/call", json!({ "name": name, "arguments": args }))?;
        response
            .get("result")
            .cloned()
            .ok_or_else(|| ToolError::Executor(format!("tool call failed: {response}")))
    }

    fn server_name(&self) -> &str {
        &self.name
    }
}

/// MCP executor that routes tool calls to MCP servers.
pub struct McpExecutor {
    clients: HashMap<String, Arc<dyn McpClient>>,
}

impl McpExecutor {
    pub fn new() -> Self {
        Self {
            clients: HashMap::new(),
        }
    }

    /// Register an MCP server client.
    pub fn register_client(&mut self, client: Arc<dyn McpClient>) {
        self.clients
            .insert(client.server_name().to_string(), client);
    }

    /// Discover tools from all registered MCP servers.
    pub fn discover_tools(&self) -> Result<Vec<ToolManifest>, ToolError> {
        let mut tools = Vec::new();

        for (server_name, client) in &self.clients {
            let mcp_tools = client.list_tools()?;
            for mcp_tool in mcp_tools {
                let manifest = ToolManifest {
                    id: format!("mcp_{}_{}", server_name, mcp_tool.name),
                    name: mcp_tool.name.clone(),
                    description: mcp_tool
                        .description
                        .unwrap_or_else(|| format!("MCP tool: {}", mcp_tool.name)),
                    version: "0.1.0".into(),
                    category: ToolCategory::Developer,
                    pack_id: Some(format!("mcp:{server_name}")),
                    input_schema: mcp_tool
                        .input_schema
                        .unwrap_or_else(|| json!({"type": "object"})),
                    output_schema: None,
                    executor: ExecutorRef::Mcp {
                        server: server_name.clone(),
                        tool: mcp_tool.name,
                    },
                    platform: vec![], // All platforms (MCP is cross-platform)
                    dependencies: vec![],
                    annotations: ToolAnnotations::default(),
                    execution: ExecutionPolicy::default(),
                };
                tools.push(manifest);
            }
        }

        Ok(tools)
    }
}

impl Default for McpExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolExecutor for McpExecutor {
    fn execute(
        &self,
        tool: &ToolManifest,
        args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        match &tool.executor {
            ExecutorRef::Mcp {
                server,
                tool: tool_name,
            } => {
                let client = self
                    .clients
                    .get(server)
                    .ok_or_else(|| ToolError::NotFound(format!("MCP server: {server}")))?;

                let result = client.call_tool(tool_name, args)?;

                // Convert MCP result to ToolResult
                Ok(ToolResult::json(result, 0))
            }
            _ => Err(ToolError::Executor(format!(
                "tool {} is not an MCP tool",
                tool.id
            ))),
        }
    }

    fn name(&self) -> &str {
        "mcp"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_client_lists_tools() {
        let mut client = MockMcpClient::new("test-server");
        client.add_tool(McpToolDefinition {
            name: "test_tool".into(),
            description: Some("A test tool".into()),
            input_schema: None,
        });

        let tools = client.list_tools().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "test_tool");
    }

    #[test]
    fn mcp_executor_discovers_tools() {
        let mut client = MockMcpClient::new("test-server");
        client.add_tool(McpToolDefinition {
            name: "test_tool".into(),
            description: Some("A test tool".into()),
            input_schema: None,
        });

        let mut executor = McpExecutor::new();
        executor.register_client(Arc::new(client));

        let tools = executor.discover_tools().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].id, "mcp_test-server_test_tool");
    }

    #[test]
    fn mcp_executor_calls_tool() {
        let mut client = MockMcpClient::new("test-server");
        client.add_tool(McpToolDefinition {
            name: "test_tool".into(),
            description: None,
            input_schema: None,
        });
        client.set_response("test_tool", json!({"result": "success"}));

        let mut executor = McpExecutor::new();
        executor.register_client(Arc::new(client));

        let tool = ToolManifest {
            id: "test".into(),
            name: "test".into(),
            description: "test".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Mcp {
                server: "test-server".into(),
                tool: "test_tool".into(),
            },
            platform: vec![],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        };

        let ctx = ExecutionContext::new("test".into());
        let result = executor.execute(&tool, json!({}), &ctx).unwrap();
        assert!(result.is_success());
    }
}
