//! Tauri commands for the user-level MCP config.
//!
//! Thin by design: the merge rules and validation live in
//! `minds_runtime_omp::mcp`, and this layer only maps errors to a shape the
//! renderer can show. No `~/.omp` path is constructed here.

use serde_json::{Map, Value};

use minds_runtime_omp::mcp::{self, McpError, McpSnapshot};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRpcError {
    pub code: String,
    pub message: String,
}

impl From<McpError> for McpRpcError {
    fn from(error: McpError) -> Self {
        let code = match error {
            McpError::InvalidName(_) | McpError::InvalidServer(_) => "invalid",
            McpError::Malformed(_) => "malformed",
            McpError::Io(_) => "io",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

/// One server as submitted by the UI. Only the fields OMP's schema needs.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInput {
    pub name: String,
    pub transport: String,
    pub target: String,
    /// Free-form key/value pairs: args are newline-separated, env/headers are
    /// `KEY=value`. The renderer normalises these before sending.
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub timeout_ms: Option<f64>,
}

fn into_document(input: McpServerInput) -> Map<String, Value> {
    let mut server = Map::new();
    match input.transport.as_str() {
        "http" | "sse" => {
            server.insert("type".to_string(), Value::String(input.transport));
            server.insert("url".to_string(), Value::String(input.target));
            if !input.headers.is_empty() {
                let map: Map<String, Value> = input
                    .headers
                    .into_iter()
                    .map(|(key, value)| (key, Value::String(value)))
                    .collect();
                server.insert("headers".to_string(), Value::Object(map));
            }
        }
        _ => {
            // The transport is sent explicitly so the shell can tell a stdio
            // edit apart from an http one and drop the old transport's fields.
            server.insert("type".to_string(), Value::String("stdio".to_string()));
            server.insert("command".to_string(), Value::String(input.target));
            if !input.args.is_empty() {
                server.insert(
                    "args".to_string(),
                    Value::Array(input.args.into_iter().map(Value::String).collect()),
                );
            }
            if !input.env.is_empty() {
                let map: Map<String, Value> = input
                    .env
                    .into_iter()
                    .map(|(key, value)| (key, Value::String(value)))
                    .collect();
                server.insert("env".to_string(), Value::Object(map));
            }
        }
    }
    if let Some(timeout) = input.timeout_ms
        && timeout >= 0.0
    {
        server.insert("timeout".to_string(), Value::from(timeout));
    }
    server
}

/// The user-level MCP config for display.
#[tauri::command]
pub fn mcp_snapshot() -> Result<McpSnapshot, McpRpcError> {
    mcp::snapshot().map_err(McpRpcError::from)
}

/// Add or replace one server in the user-level config.
#[tauri::command]
pub fn mcp_upsert_server(input: McpServerInput) -> Result<McpSnapshot, McpRpcError> {
    let name = input.name.clone();
    mcp::upsert(name, into_document(input)).map_err(McpRpcError::from)
}

/// Remove one server, including its allow/deny list entries.
#[tauri::command]
pub fn mcp_remove_server(name: String) -> Result<McpSnapshot, McpRpcError> {
    mcp::remove(&name).map_err(McpRpcError::from)
}

/// Flip a server's enabled flag via OMP's allow/deny lists.
#[tauri::command]
pub fn mcp_set_enabled(name: String, enabled: bool) -> Result<McpSnapshot, McpRpcError> {
    mcp::set_enabled(&name, enabled).map_err(McpRpcError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(transport: &str, target: &str) -> McpServerInput {
        McpServerInput {
            name: "test".to_string(),
            transport: transport.to_string(),
            target: target.to_string(),
            args: Vec::new(),
            env: Vec::new(),
            headers: Vec::new(),
            timeout_ms: None,
        }
    }

    #[test]
    fn stdio_server_declares_transport_and_keeps_args() {
        let mut value = input("stdio", "npx");
        value.args = vec!["-y".to_string(), "srv".to_string()];
        let document = into_document(value);
        assert_eq!(
            document.get("command"),
            Some(&Value::String("npx".to_string()))
        );
        // Explicit transport lets the shell detect a stdio↔http switch. The
        // store still writes the canonical shape (without `type`) for stdio.
        assert_eq!(document["type"], Value::String("stdio".to_string()));
        assert_eq!(document["args"].as_array().expect("array").len(), 2);
    }

    #[test]
    fn editing_without_optional_fields_sends_no_overwrite() {
        // The form only knows name/transport/target. Empty optional fields
        // must be absent from the patch so the host preserves the stored ones,
        // not an instruction to clear them.
        let document = into_document(input("stdio", "npx"));
        assert!(document.get("args").is_none());
        assert!(document.get("env").is_none());
        assert!(document.get("timeout").is_none());
        assert!(document.get("headers").is_none());
    }

    #[test]
    fn http_server_uses_url_and_headers() {
        let mut value = input("http", "https://example.test/mcp");
        value.headers = vec![("Authorization".to_string(), "Bearer x".to_string())];
        let document = into_document(value);
        assert_eq!(document["type"], Value::String("http".to_string()));
        assert_eq!(
            document["url"],
            Value::String("https://example.test/mcp".to_string())
        );
        assert_eq!(
            document["headers"]["Authorization"],
            Value::String("Bearer x".to_string())
        );
    }

    #[test]
    fn a_negative_timeout_is_not_written() {
        let mut value = input("stdio", "srv");
        value.timeout_ms = Some(-1.0);
        assert!(into_document(value).get("timeout").is_none());
    }
}
