//! All reads and changes use the adapter's merged MCP view. A third-party
//! configuration with the same name must not be silently repurposed.

use std::path::{Path, PathBuf};

use minds_capability::{Check, Kind, Registry, Status, catalog};
use minds_runtime_omp::mcp::{self, McpServer, McpSnapshot};

use super::remote::Provider;

pub(super) fn path() -> Result<PathBuf, String> {
    mcp::config_path().ok_or_else(|| "无法确定工具扩展配置目录。".into())
}

fn matching<'a>(snapshot: &'a McpSnapshot, id: &str) -> Result<Option<&'a McpServer>, String> {
    let server = snapshot.servers.iter().find(|s| s.name == id);
    if let (Some(s), Some(provider)) = (server, Provider::for_id(id))
        && (s.transport != "http" || (s.target != provider.url() && !legacy(s)))
    {
        return Err(format!(
            "工具扩展中已有同名服务 {id}，请检查地址和传输方式。"
        ));
    }
    Ok(server)
}

// Users must still be able to switch off an older installation. Its original
// header template was not expandable, so never attest it as functional.
fn legacy(server: &McpServer) -> bool {
    server.name == "context7" && server.target == "https://mcp.context7.com/mcp"
}

fn supported(server: &McpServer) -> Result<(), String> {
    if legacy(server) {
        return Err(
            "检测到旧版 Context7 配置，无法验证授权。请在工具扩展中检查原服务，当前配置已保留。"
                .into(),
        );
    }
    Ok(())
}

fn required<'a>(snapshot: &'a McpSnapshot, id: &str) -> Result<&'a McpServer, String> {
    matching(snapshot, id)?.ok_or_else(|| format!("工具扩展中没有 {id} 服务，请先完成配置。"))
}

fn enabled(snapshot: &McpSnapshot, id: &str) -> Result<(), String> {
    let server = required(snapshot, id)?;
    supported(server)?;
    if !server.enabled {
        return Err(format!("请先启用 {id} 服务。"));
    }
    Ok(())
}

pub(super) fn check(id: &str) -> Result<(), String> {
    enabled(&mcp::snapshot().map_err(|e| e.to_string())?, id)?;
    if id == "context-mode" {
        super::context_mode::check(&path()?)?;
    }
    Ok(())
}

pub(super) fn preflight(reg: &Registry, id: &str, path: &Path) -> Result<(), String> {
    let snapshot = mcp::snapshot_at(path).map_err(|e| e.to_string())?;
    if let Some(server) = matching(&snapshot, id)? {
        supported(server)?;
        if id == "context-mode" {
            return super::context_mode::check(path);
        }
        if reg.get(id).is_none() && id != "hindsight" {
            return Err(format!("工具扩展中已有独立配置的 {id}，请先检查原配置。"));
        }
    }
    Ok(())
}

// Do not overwrite the user's headers or re-enable a disabled installation.
pub(super) fn install(reg: &mut Registry, id: &str, path: &Path) -> Result<(), String> {
    let mut snapshot = mcp::snapshot_at(path).map_err(|e| e.to_string())?;
    let disabled = reg
        .get(id)
        .is_some_and(|entry| entry.status == Status::Disabled);
    if matching(&snapshot, id)?.is_none() {
        let mut config = match Provider::for_id(id) {
            Some(provider) => provider.config(),
            None if id == "context-mode" => super::context_mode::config(),
            None => return Ok(()),
        };
        if disabled {
            config.insert("enabled".into(), false.into());
        }
        snapshot = mcp::insert_at(path, id.into(), config).map_err(|e| e.to_string())?;
    }
    let server = required(&snapshot, id)?;
    supported(server)?;
    if id == "context-mode" && server.enabled {
        super::context_mode::check(path)?;
    }
    if !server.enabled {
        reg.set_enabled(id, false).map_err(|e| e.to_string())?;
    } else if disabled {
        set(path, id, false)?;
    }
    Ok(())
}

fn set(path: &Path, id: &str, on: bool) -> Result<(), String> {
    let next = mcp::set_enabled_at(path, id, on).map_err(|e| e.to_string())?;
    if required(&next, id)?.enabled != on {
        return Err(format!("无法确认 {id} 启用状态，请检查工具扩展配置。"));
    }
    Ok(())
}

pub(super) fn toggle(
    mut reg: Registry,
    id: &str,
    on: bool,
    path: &Path,
    save: impl FnOnce(&Registry) -> Result<(), String>,
) -> Result<Registry, String> {
    let snapshot = mcp::snapshot_at(path).map_err(|e| e.to_string())?;
    let previous = required(&snapshot, id)?.enabled;
    reg.set_enabled(id, on).map_err(|e| e.to_string())?;
    if previous != on {
        set(path, id, on)?;
    }
    if let Err(error) = save(&reg) {
        if previous != on
            && let Err(restore) = set(path, id, previous)
        {
            return Err(format!("{error}。未能恢复工具扩展状态：{restore}"));
        }
        return Err(error);
    }
    Ok(reg)
}

// A session must not keep advertising a missing or disabled MCP server. This
// projection never writes to the registry or the user's MCP configuration.
pub(super) fn reconcile(reg: &mut Registry, read: impl FnOnce() -> Result<McpSnapshot, String>) {
    let managed: Vec<_> = catalog::builtin()
        .into_iter()
        .filter(|m| {
            m.kind == Kind::Mcp && reg.get(&m.id).is_some_and(|e| e.status != Status::Disabled)
        })
        .collect();
    if managed.is_empty() {
        return;
    }
    let snapshot = read();
    for manifest in managed {
        let id = manifest.id.as_str();
        let result = snapshot
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|s| required(s, id))
            .and_then(|server| {
                if server.enabled {
                    supported(server)?;
                    if id == "context-mode" {
                        let source = snapshot.as_ref().map_err(Clone::clone)?;
                        super::context_mode::check(Path::new(&source.path))?;
                    }
                }
                Ok(server)
            });
        match result {
            Ok(server) if !server.enabled => {
                let _ = reg.set_enabled(id, false);
            }
            Err(reason)
                if reg
                    .get(id)
                    .is_some_and(|e| !matches!(e.status, Status::Failed { .. })) =>
            {
                let _ = reg.record(id, Check::RuntimeLoadable, Err(reason));
            }
            _ => {}
        }
    }
}
