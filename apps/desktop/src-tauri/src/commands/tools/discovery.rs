//! Stage stdio clients and their manifests without holding either shared lock.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use minds_runtime_omp::mcp::{StdioServer, stdio_servers_at};
use minds_tool_system::{
    McpClient, McpExecutor, McpToolDefinition, StdioMcpClient, ToolError, ToolGateway,
};
use serde_json::Value;

struct ConfiguredServer {
    path: PathBuf,
    launch: StdioServer,
    client: StdioMcpClient,
}

impl ConfiguredServer {
    fn start(path: &Path, launch: StdioServer) -> Result<Self, ToolError> {
        let args = launch.args.iter().map(String::as_str).collect::<Vec<_>>();
        let timeout = launch
            .timeout_ms
            .map(|ms| Duration::from_secs_f64(ms / 1000.0));
        let client = StdioMcpClient::spawn_with(
            &launch.name,
            &launch.command,
            &args,
            &launch.env,
            launch.cwd.as_deref(),
            timeout,
        )?;
        Ok(Self {
            path: path.to_owned(),
            launch,
            client,
        })
    }
}

impl McpClient for ConfiguredServer {
    fn server_name(&self) -> &str {
        self.client.server_name()
    }

    fn list_tools(&self) -> Result<Vec<McpToolDefinition>, ToolError> {
        self.client.list_tools()
    }

    fn call_tool(&self, name: &str, args: Value) -> Result<Value, ToolError> {
        // Settings can disable or edit the server between discoveries.
        let enabled =
            stdio_servers_at(&self.path).map_err(|e| ToolError::Executor(e.to_string()))?;
        if !enabled.contains(&self.launch) {
            return Err(ToolError::PermissionDenied(
                "MCP 服务器已停用或配置已变更，请重新发现工具".into(),
            ));
        }
        self.client.call_tool(name, args)
    }
}

pub(super) fn refresh(
    path: &Path,
    gateway: &ToolGateway,
    mcp: &Mutex<McpExecutor>,
) -> Result<usize, String> {
    static REFRESH: Mutex<()> = Mutex::new(());
    let _refresh = REFRESH
        .try_lock()
        .map_err(|_| "MCP 发现已在执行，请稍后重试")?;
    let mut next = McpExecutor::new();
    let mut tools = HashMap::new();
    let mut errors = Vec::new();
    let servers = stdio_servers_at(path).unwrap_or_else(|e| {
        errors.push(e.to_string());
        Vec::new()
    });
    for launch in servers {
        let name = launch.name.clone();
        let timeout_ms = launch.timeout_ms;
        let discovered = ConfiguredServer::start(path, launch)
            .and_then(|client| next.discover_client(Arc::new(client)));
        match discovered {
            Ok(manifests) => {
                for mut tool in manifests {
                    if let Some(ms) = timeout_ms.filter(|ms| *ms > 0.0) {
                        tool.execution.timeout_ms = ms.ceil() as u64;
                    }
                    if tools.insert(tool.id.clone(), tool).is_some() {
                        return Err(format!("MCP 工具 ID 重复，无法注册服务器 {name}"));
                    }
                }
            }
            Err(e) => errors.push(format!("{name}：{e}")),
        }
    }

    // Wait for in-flight MCP calls before acquiring the registry, then publish
    // once. Retire old processes only after both guards have been released.
    let mut count = 0;
    let previous = {
        let mut current = mcp.lock().map_err(|e| format!("锁失败：{e}"))?;
        let mut registry = gateway
            .registry()
            .lock()
            .map_err(|e| format!("锁失败：{e}"))?;
        registry.clear_discovered_mcp();
        for (id, tool) in tools {
            if registry.get(&id).is_some() {
                errors.push(format!("MCP 工具 ID 与已有工具冲突：{id}"));
            } else {
                registry.register(tool);
                count += 1;
            }
        }
        std::mem::replace(&mut *current, next)
    };
    drop(previous);
    if errors.is_empty() {
        Ok(count)
    } else {
        Err(format!(
            "已发现 {count} 个工具，MCP 发现出错：{}",
            errors.join("；")
        ))
    }
}

#[cfg(test)]
mod tests;
