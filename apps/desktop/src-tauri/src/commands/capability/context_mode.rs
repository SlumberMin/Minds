//! Probe the same stdio entry that a new session will load. No user-supplied
//! command, arguments or environment are executed by the installation probe.
use super::record;
use minds_capability::{Check, Registry};
use minds_tool_system::{McpClient, StdioMcpClient};
use serde_json::{Map, Value, json};
use std::path::Path;

const ID: &str = "context-mode";
pub(super) const COMMAND: &str = if cfg!(windows) { "npx.cmd" } else { "npx" };
// npm verifies the package's dist.integrity when populating its cache. Pin the
// release, disable lifecycle scripts and do not inherit a project registry.
// The standalone stdio server needs a spawn-cwd profile. The native OMP
// plugin profile reads pi:ctx.cwd, which is absent from stdio requests.
const ARGS: &[&str] = &[
    "--yes",
    "--ignore-scripts",
    "--registry=https://registry.npmjs.org",
    "context-mode@2.2.20",
    "server",
    "--agent",
    "opencode",
];

pub(super) fn config() -> Map<String, Value> {
    Map::from_iter([
        ("command".into(), json!(COMMAND)),
        ("args".into(), json!(ARGS)),
    ])
}

pub(super) fn check(path: &Path) -> Result<(), String> {
    let servers = minds_runtime_omp::mcp::stdio_servers_at(path).map_err(|e| e.to_string())?;
    if servers.iter().any(|s| {
        s.name == ID
            && s.command == COMMAND
            && s.args == ARGS
            && s.env.is_empty()
            && s.cwd.is_none()
    }) {
        return Ok(());
    }
    Err("工具扩展中已有不同或停用的 context-mode 配置，已保留原设置。请先检查命令和参数。".into())
}

pub(super) fn verify(reg: &mut Registry) -> Result<(), String> {
    let connected = StdioMcpClient::spawn_with(
        ID,
        COMMAND,
        ARGS,
        &Default::default(),
        None,
        Some(std::time::Duration::from_secs(120)),
    )
    .map_err(|e| format!("无法启动 Context Mode，请检查 Node.js 24.15 以上版本、npm 和网络。{e}"));
    record(
        reg,
        ID,
        Check::RuntimeLoadable,
        connected.as_ref().map(|_| ()).map_err(Clone::clone),
    )?;
    probe(reg, &connected?)
}

fn probe(reg: &mut Registry, client: &dyn McpClient) -> Result<(), String> {
    let tools = client
        .list_tools()
        .map_err(|e| e.to_string())
        .and_then(|list| {
            for required in ["ctx_search", "ctx_execute", "ctx_stats"] {
                if !list.iter().any(|tool| tool.name == required) {
                    return Err(format!("Context Mode 缺少工具 {required}。"));
                }
            }
            Ok(())
        });
    record(reg, ID, Check::ToolsAvailable, tools)?;
    let live = client
        .call_tool("ctx_stats", json!({}))
        .map_err(|e| e.to_string())
        .and_then(|result| {
            if result["isError"] == true
                || !result["content"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["type"] == "text"
                            && item["text"].as_str().is_some_and(|s| !s.trim().is_empty())
                    })
                })
            {
                return Err("Context Mode 未返回有效的只读统计。".into());
            }
            Ok(())
        });
    record(reg, ID, Check::LiveTest, live)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "uses the npm cache and a real Context Mode server"]
    fn pinned_context_mode_responds_to_the_full_probe() {
        let mut reg = Registry::default();
        reg.install(minds_capability::catalog::context_mode())
            .unwrap();
        record(&mut reg, ID, Check::Installed, Ok(())).unwrap();
        verify(&mut reg).unwrap();
        assert_eq!(reg.get(ID).unwrap().status, minds_capability::Status::Ready);
    }
}
