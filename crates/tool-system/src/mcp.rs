//! MCP bridge — integrate MCP server tools into MTS.
//!
//! This module provides a bridge between MTS and MCP (Model Context Protocol)
//! servers. It discovers tools from MCP servers and wraps them as MTS tools,
//! allowing unified tool management across native, script, and MCP tools.

use std::collections::HashMap;
use std::process::Command;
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
    #[serde(rename = "inputSchema", alias = "input_schema")]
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

mod stdio;
pub use stdio::StdioMcpClient;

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

        for client in self.clients.values() {
            tools.extend(Self::manifests(client.as_ref())?);
        }
        Ok(tools)
    }

    /// List once, before publishing a live client. Failed servers are not retained.
    pub fn discover_client(
        &mut self,
        client: Arc<dyn McpClient>,
    ) -> Result<Vec<ToolManifest>, ToolError> {
        let tools = Self::manifests(client.as_ref())?;
        self.register_client(client);
        Ok(tools)
    }

    fn manifests(client: &dyn McpClient) -> Result<Vec<ToolManifest>, ToolError> {
        let server_name = client.server_name();
        let mut tools = Vec::new();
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
                    server: server_name.to_owned(),
                    tool: mcp_tool.name,
                },
                platform: vec![], // All platforms (MCP is cross-platform)
                dependencies: vec![],
                annotations: ToolAnnotations::default(),
                execution: ExecutionPolicy::default(),
            };
            tools.push(manifest);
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

                if result.get("isError") == Some(&Value::Bool(true)) {
                    let message = result["content"]
                        .as_array()
                        .and_then(|items| items.iter().find_map(|item| item["text"].as_str()))
                        .unwrap_or("MCP tool reported an error");
                    return Ok(ToolResult::error("mcp_error", message, 0));
                }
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
