//! Capability center commands (ADR-0030). Install saves the manifest and
//! wires the runtime config; verify runs the four checks for real and only
//! then marks the capability Ready. The first provider is AnySearch (remote
//! streamable-HTTP MCP, anonymous): no local program to install.

use minds_capability::{Check, Entry, catalog};
use serde_json::{Value, json};

const ANYSEARCH_URL: &str = "https://api.anysearch.com/mcp";
const ANYSEARCH_NAME: &str = "anysearch";
const ANYSEARCH_CLIENT_HEADER: &str = "X-Anysearch-Client";
const ANYSEARCH_CLIENT_VALUE: &str = "mcp/1.0.0";

fn manifest(id: &str) -> Result<minds_capability::Manifest, String> {
    catalog::builtin()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("unknown capability: {id}"))
}

#[tauri::command]
pub fn capability_list() -> Vec<Entry> {
    let reg = crate::capability_inject::load();
    let mut out: Vec<Entry> = reg.entries().to_vec();
    for m in catalog::builtin() {
        if reg.get(&m.id).is_none() {
            out.push(Entry {
                manifest: m,
                status: minds_capability::Status::Disabled,
            });
        }
    }
    out
}

#[tauri::command]
pub fn capability_install(id: String) -> Result<Vec<Entry>, String> {
    let m = manifest(&id)?;
    match id.as_str() {
        "anysearch" => {
            let mut server = serde_json::Map::new();
            server.insert("type".into(), json!("http"));
            server.insert("url".into(), json!(ANYSEARCH_URL));
            // Required by the upstream docs (capability-ecosystem-landscape.md).
            server.insert(
                "headers".into(),
                json!({ ANYSEARCH_CLIENT_HEADER: ANYSEARCH_CLIENT_VALUE }),
            );
            minds_runtime_omp::mcp::upsert(ANYSEARCH_NAME.into(), server)
                .map_err(|e| e.to_string())?;
        }
        other => return Err(format!("{other} 的安装流程尚未实现")),
    }
    let mut reg = crate::capability_inject::load_for_update()?;
    reg.install(m).map_err(|e| e.to_string())?;
    crate::capability_inject::save(&reg).map_err(|e| e.to_string())?;
    Ok(capability_list())
}

#[tauri::command]
pub fn capability_set_enabled(id: String, enabled: bool) -> Result<Vec<Entry>, String> {
    let mut reg = crate::capability_inject::load_for_update()?;
    reg.set_enabled(&id, enabled).map_err(|e| e.to_string())?;
    if id == "anysearch" {
        let _ = minds_runtime_omp::mcp::set_enabled(ANYSEARCH_NAME, enabled);
    }
    crate::capability_inject::save(&reg).map_err(|e| e.to_string())?;
    Ok(capability_list())
}

/// Minimal streamable-HTTP MCP client: JSON or SSE replies, session header.
struct Mcp {
    http: reqwest::Client,
    session: Option<String>,
    next: u64,
}

impl Mcp {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let body = json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params});
        let mut req = self
            .http
            .post(ANYSEARCH_URL)
            .header("Accept", "application/json, text/event-stream")
            .header(ANYSEARCH_CLIENT_HEADER, ANYSEARCH_CLIENT_VALUE)
            .json(&body);
        if let Some(s) = &self.session {
            req = req.header("Mcp-Session-Id", s);
        }
        let resp = req.send().await.map_err(|e| format!("连接失败：{e}"))?;
        let status = resp.status();
        if let Some(s) = resp
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            self.session = Some(s.to_owned());
        }
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status.as_u16() == 429 {
            return Err("被限流（匿名额度），稍后再试或配置 API Key".into());
        }
        if !status.is_success() {
            return Err(format!("HTTP {status}"));
        }
        let payload = text
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .next_back()
            .map_or(text.as_str(), str::trim);
        let v: Value = serde_json::from_str(payload).map_err(|e| format!("无法解析回复：{e}"))?;
        if let Some(err) = v.get("error") {
            return Err(format!("MCP 错误：{err}"));
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn notify(&self, method: &str) {
        let mut req = self
            .http
            .post(ANYSEARCH_URL)
            .header("Accept", "application/json, text/event-stream")
            .header(ANYSEARCH_CLIENT_HEADER, ANYSEARCH_CLIENT_VALUE)
            .json(&json!({"jsonrpc":"2.0","method":method}));
        if let Some(s) = &self.session {
            req = req.header("Mcp-Session-Id", s);
        }
        let _ = req.send().await;
    }
}

async fn verify_anysearch(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "anysearch";
    let snap = minds_runtime_omp::mcp::snapshot().map_err(|e| e.to_string())?;
    let server = snap.servers.iter().find(|s| s.name == ANYSEARCH_NAME);
    let installed = match server {
        Some(s) if s.target == ANYSEARCH_URL => Ok(()),
        Some(_) => Err("mcp.json 里的 anysearch 地址不是官方地址".into()),
        None => Err("mcp.json 里没有 anysearch".into()),
    };
    record(reg, id, Check::Installed, installed)?;
    record(
        reg,
        id,
        Check::RuntimeLoadable,
        if server.is_some_and(|s| s.enabled && s.transport == "http") {
            Ok(())
        } else {
            Err("OMP 配置中该服务器未启用或不是 http 传输".into())
        },
    )?;
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut mcp = Mcp {
        http,
        session: None,
        next: 0,
    };
    let tools = async {
        mcp.call(
            "initialize",
            json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"minds","version":env!("CARGO_PKG_VERSION")}}),
        )
        .await?;
        mcp.notify("notifications/initialized").await;
        let list = mcp.call("tools/list", json!({})).await?;
        let names: Vec<String> = list["tools"]
            .as_array()
            .map(|a| a.iter().filter_map(|t| t["name"].as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        if names.iter().any(|n| n == "search") {
            Ok(names)
        } else {
            Err(format!("工具列表里没有 search：{names:?}"))
        }
    }
    .await;
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.as_ref().map(|_| ()).map_err(Clone::clone),
    )?;
    tools?;
    let live = mcp
        .call(
            "tools/call",
            json!({"name":"search","arguments":{"query":"Tauri 2 release"}}),
        )
        .await
        .and_then(|r| {
            if r["isError"].as_bool() == Some(true) {
                Err(format!("search 返回错误：{}", r["content"]))
            } else if r["content"].as_array().is_some_and(|a| !a.is_empty()) {
                Ok(())
            } else {
                Err("search 返回为空".into())
            }
        });
    record(reg, id, Check::LiveTest, live)
}

fn record(
    reg: &mut minds_capability::Registry,
    id: &str,
    check: Check,
    result: Result<(), String>,
) -> Result<(), String> {
    let failed = result.clone().err();
    reg.record(id, check, result).map_err(|e| e.to_string())?;
    failed.map_or(Ok(()), Err)
}

/// Run the four checks for real; Ready only when all pass. The verdict is
/// saved either way so the UI shows which check failed.
#[tauri::command]
pub async fn capability_verify(id: String) -> Result<Vec<Entry>, String> {
    let mut reg = crate::capability_inject::load_for_update()?;
    if reg.get(&id).is_none() {
        return Err("请先安装".into());
    }
    let outcome = match id.as_str() {
        "anysearch" => verify_anysearch(&mut reg).await,
        other => Err(format!("{other} 的验证流程尚未实现")),
    };
    crate::capability_inject::save(&reg).map_err(|e| e.to_string())?;
    if let Err(e) = &outcome {
        crate::logging::warn("capability", &format!("{id} verify failed: {e}"));
    }
    Ok(capability_list())
}
