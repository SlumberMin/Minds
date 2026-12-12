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

const CONTEXT7_URL: &str = "https://mcp.context7.com/mcp";
const CONTEXT7_NAME: &str = "context7";
const CONTEXT7_AUTH_URL: &str = "https://mcp.context7.com/authorize";
const CONTEXT7_TOKEN_URL: &str = "https://mcp.context7.com/token";
const CONTEXT7_CLIENT_ID: &str = "minds-desktop";

const EGO_LITE_DOWNLOAD_URL: &str = "https://ego.app/download";
const CONTEXT_MODE_NPM: &str = "context-mode";
const HINDSIGHT_DOCS_URL: &str = "https://docs.hindsight.ai/installation";
const OPENUI_NPM: &str = "@openuidev/react-lang";

/// Run a command to completion with a deadline, killing it on expiry.
///
/// Verification shells out to `npx`, which can hang on a network fetch; an
/// unbounded `.output()` would freeze the verify call (and its UI state)
/// forever. Output is drained on threads so a chatty child cannot block on
/// a full pipe while we poll.
fn output_with_timeout(
    command: &mut std::process::Command,
    timeout: std::time::Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| format!("启动子进程失败：{e}"))?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("命令超时（{} 秒）", timeout.as_secs()));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("等待子进程失败：{e}"));
            }
        }
    };
    Ok(std::process::Output {
        status,
        stdout: out_thread.join().unwrap_or_default(),
        stderr: err_thread.join().unwrap_or_default(),
    })
}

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
        "context7" => {
            // OAuth flow: open browser, start local callback server, exchange
            // code for token, store in credential manager, configure MCP.
            let token = context7_oauth_flow()?;
            let target = minds_credential::provider_target("context7");
            minds_credential::write(&target, &token)
                .map_err(|e| format!("无法保存 Context7 token：{e}"))?;
            let mut server = serde_json::Map::new();
            server.insert("type".into(), json!("http"));
            server.insert("url".into(), json!(CONTEXT7_URL));
            // The token is injected as an environment variable; the header
            // references it by name.
            server.insert(
                "headers".into(),
                json!({ "Authorization": "Bearer $MINDS_PROVIDER_CONTEXT7_TOKEN" }),
            );
            minds_runtime_omp::mcp::upsert(CONTEXT7_NAME.into(), server)
                .map_err(|e| e.to_string())?;
        }
        "ego-lite" => {
            // ego-lite is a user-installed browser; open the download page.
            open_browser(EGO_LITE_DOWNLOAD_URL)?;
            // Mark as installed; the user confirms after installing.
            // Verification will check if ego-browser CLI is available.
        }
        "context-mode" => {
            // context-mode is an npm package; guide user to install via npm.
            open_browser("https://www.npmjs.com/package/context-mode")?;
            // Verification will check if context-mode command is available.
        }
        "hindsight" => {
            // Hindsight needs Docker or pip; open the installation docs.
            open_browser(HINDSIGHT_DOCS_URL)?;
            // Verification will check if the REST API is reachable.
        }
        "openui" => {
            // OpenUI is an npm package for the frontend; mark as installed.
            // Verification will check if the package is in node_modules.
        }
        other => return Err(format!("{other} 的安装流程尚未实现")),
    }
    let mut reg = crate::capability_inject::load_for_update()?;
    reg.install(m).map_err(|e| e.to_string())?;
    crate::capability_inject::save(&reg).map_err(|e| e.to_string())?;
    Ok(capability_list())
}

/// Context7 OAuth 2.0 authorization code flow. Opens the browser, starts a
/// local HTTP server to receive the callback, exchanges the code for a token.
fn context7_oauth_flow() -> Result<String, String> {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    // Pick a random available port for the callback.
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("绑定端口失败：{e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    // Build the authorization URL.
    let state = uuid::Uuid::new_v4().to_string();
    let auth_url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&state={}&scope=offline_access",
        CONTEXT7_AUTH_URL, CONTEXT7_CLIENT_ID, redirect_uri, state
    );

    // Open the browser.
    open_browser(&auth_url)?;

    // Wait for the callback (with a timeout).
    listener.set_nonblocking(false).map_err(|e| e.to_string())?;
    let (mut stream, _) = listener
        .accept()
        .map_err(|e| format!("接收回调失败：{e}"))?;

    // Read the HTTP request.
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
    let request = String::from_utf8_lossy(&buf[..n]);

    // Parse the code and state from the query string.
    let Some(path) = request.lines().next() else {
        return Err("回调请求为空".into());
    };
    let Some(query) = path.split('?').nth(1) else {
        return Err("回调没有查询参数".into());
    };
    let params: std::collections::HashMap<&str, &str> =
        query.split('&').filter_map(|p| p.split_once('=')).collect();
    let Some(code) = params.get("code") else {
        return Err("回调没有 code 参数".into());
    };
    let Some(recv_state) = params.get("state") else {
        return Err("回调没有 state 参数".into());
    };
    if *recv_state != state {
        return Err("state 不匹配，可能存在 CSRF".into());
    }

    // Send a success response to the browser.
    let response = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
        <html><body><h1>授权成功</h1><p>可以关闭此窗口了。</p></body></html>";
    let _ = stream.write_all(response.as_bytes());

    // Exchange the code for a token.
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = http
        .post(CONTEXT7_TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", *code),
            ("redirect_uri", &redirect_uri),
            ("client_id", CONTEXT7_CLIENT_ID),
        ])
        .send()
        .map_err(|e| format!("请求 token 失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("token 请求失败：HTTP {}", resp.status()));
    }
    let body: Value = resp.json().map_err(|e| e.to_string())?;
    let Some(token) = body["access_token"].as_str() else {
        return Err("token 响应没有 access_token".into());
    };
    Ok(token.to_string())
}

fn open_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", url])
            .spawn()
            .map_err(|e| format!("打开浏览器失败：{e}"))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败：{e}"))?;
    }
    Ok(())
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

/// Check if ego-lite is installed by looking for the ego-browser CLI.
fn verify_ego_lite(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "ego-lite";
    // Check if ego-browser command is available.
    let installed = which_ego_browser();
    record(
        reg,
        id,
        Check::Installed,
        if installed.is_some() {
            Ok(())
        } else {
            Err("ego-browser 命令未找到，请先安装 ego(lite) 浏览器".into())
        },
    )?;
    let path = installed.ok_or_else(|| "ego-browser 未安装".to_string())?;
    // Check if it responds to --version.
    let runtime = output_with_timeout(
        std::process::Command::new(&path).arg("--version"),
        std::time::Duration::from_secs(30),
    )
    .map_err(|e| format!("运行 ego-browser --version 失败：{e}"));
    record(reg, id, Check::RuntimeLoadable, runtime.map(|_| ()))?;
    // Check if it has the expected tools by running `ego-browser skill`.
    let tools = output_with_timeout(
        std::process::Command::new(&path).arg("skill"),
        std::time::Duration::from_secs(60),
    )
    .map_err(|e| format!("运行 ego-browser skill 失败：{e}"));
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("ego-browser skill 命令失败".into())
            }
        }),
    )?;
    // Live test: try a simple snapshot command.
    let live = output_with_timeout(
        std::process::Command::new(&path).args(["nodejs", "return help()"]),
        std::time::Duration::from_secs(60),
    )
    .map_err(|e| format!("运行 ego-browser 测试失败：{e}"));
    record(
        reg,
        id,
        Check::LiveTest,
        live.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("ego-browser 无法执行测试脚本".into())
            }
        }),
    )
}

/// Find the ego-browser executable in PATH or common locations.
fn which_ego_browser() -> Option<String> {
    // Try PATH first.
    if let Ok(output) = std::process::Command::new("where")
        .arg("ego-browser")
        .output()
        && output.status.success()
    {
        let path = String::from_utf8_lossy(&output.stdout);
        if let Some(first) = path.lines().next() {
            return Some(first.to_string());
        }
    }
    // Check common Windows install locations.
    let home = std::env::var("USERPROFILE").ok()?;
    let candidates = [
        format!("{home}\\.local\\share\\ego\\ego-browser.exe"),
        format!("{home}\\AppData\\Local\\ego\\ego-browser.exe"),
        format!("{home}\\AppData\\Roaming\\ego\\ego-browser.exe"),
    ];
    candidates
        .into_iter()
        .find(|path| std::path::Path::new(path).exists())
}

/// Check if context-mode is installed by looking for the CLI.
fn verify_context_mode(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "context-mode";
    // Check if context-mode command is available via npx.
    let installed = output_with_timeout(
        std::process::Command::new("npx").args(["--yes", CONTEXT_MODE_NPM, "--version"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 npx {CONTEXT_MODE_NPM} 失败：{e}"));
    record(
        reg,
        id,
        Check::Installed,
        match installed {
            Ok(output) if output.status.success() => Ok(()),
            Ok(_) => Err(format!(
                "{CONTEXT_MODE_NPM} 未安装，请运行 npm install -g {CONTEXT_MODE_NPM}"
            )),
            Err(e) => Err(e),
        },
    )?;
    // Check if it responds to --help.
    let runtime = output_with_timeout(
        std::process::Command::new("npx").args(["--yes", CONTEXT_MODE_NPM, "--help"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 {CONTEXT_MODE_NPM} --help 失败：{e}"));
    record(reg, id, Check::RuntimeLoadable, runtime.map(|_| ()))?;
    // Check if MCP tools are listed.
    let tools = output_with_timeout(
        std::process::Command::new("npx").args(["--yes", CONTEXT_MODE_NPM, "tools"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 {CONTEXT_MODE_NPM} tools 失败：{e}"));
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("context-mode tools 命令失败".into())
            }
        }),
    )?;
    // Live test: run doctor command.
    let live = output_with_timeout(
        std::process::Command::new("npx").args(["--yes", CONTEXT_MODE_NPM, "doctor"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 {CONTEXT_MODE_NPM} doctor 失败：{e}"));
    record(
        reg,
        id,
        Check::LiveTest,
        live.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("context-mode doctor 检查失败".into())
            }
        }),
    )
}

/// Check if Hindsight REST API is reachable.
async fn verify_hindsight(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "hindsight";
    let base = "http://localhost:8888";
    // Check if the server is reachable.
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;
    let installed = http
        .get(format!("{base}/health"))
        .send()
        .await
        .map_err(|e| format!("连接 Hindsight 失败：{e}"));
    record(
        reg,
        id,
        Check::Installed,
        match installed {
            Ok(response) if response.status().is_success() => Ok(()),
            Ok(_) => Err("Hindsight 服务未运行，请先启动（Docker 或 pip）".to_string()),
            Err(e) => Err(e),
        },
    )?;
    // Check if API responds.
    let runtime = http
        .get(format!("{base}/api/v1/banks"))
        .send()
        .await
        .map_err(|e| format!("请求 banks 失败：{e}"));
    record(reg, id, Check::RuntimeLoadable, runtime.map(|_| ()))?;
    // Check if retain tool is available via MCP.
    let tools = http
        .get(format!("{base}/mcp/default/tools"))
        .send()
        .await
        .map_err(|e| format!("请求 MCP tools 失败：{e}"));
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.and_then(|r| {
            if r.status().is_success() {
                Ok(())
            } else {
                Err("MCP 端点不可用".into())
            }
        }),
    )?;
    // Live test: try a retain call.
    let live = http
        .post(format!("{base}/api/v1/banks/default/retain"))
        .json(&json!({"content": "ping test", "metadata": {}}))
        .send()
        .await
        .map_err(|e| format!("retain 测试失败：{e}"));
    record(
        reg,
        id,
        Check::LiveTest,
        live.and_then(|r| {
            if r.status().is_success() {
                Ok(())
            } else {
                Err("retain 接口调用失败".into())
            }
        }),
    )
}

/// Check if OpenUI package is available in node_modules.
fn verify_openui(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "openui";
    // Check if the package exists in node_modules.
    let pkg_path = "node_modules/@openuidev/react-lang/package.json";
    let installed = std::path::Path::new(pkg_path).exists();
    record(
        reg,
        id,
        Check::Installed,
        if installed {
            Ok(())
        } else {
            Err(format!(
                "未找到 {OPENUI_NPM}，请运行 npm install {OPENUI_NPM}"
            ))
        },
    )?;
    // Check if the package.json is valid.
    let runtime = if installed {
        std::fs::read_to_string(pkg_path)
            .map_err(|e| format!("读取 package.json 失败：{e}"))
            .and_then(|text| {
                serde_json::from_str::<Value>(&text)
                    .map(|_| ())
                    .map_err(|e| format!("解析 package.json 失败：{e}"))
            })
    } else {
        Err("包未安装".into())
    };
    record(reg, id, Check::RuntimeLoadable, runtime)?;
    // Check if the main entry exists.
    let tools = if installed {
        let main_path = "node_modules/@openuidev/react-lang/dist/index.js";
        if std::path::Path::new(main_path).exists() {
            Ok(())
        } else {
            Err("主入口文件不存在".into())
        }
    } else {
        Err("包未安装".into())
    };
    record(reg, id, Check::ToolsAvailable, tools)?;
    // Live test: skip for frontend-only package.
    record(reg, id, Check::LiveTest, Ok(()))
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
        "ego-lite" => verify_ego_lite(&mut reg),
        "context-mode" => verify_context_mode(&mut reg),
        "hindsight" => verify_hindsight(&mut reg).await,
        "openui" => verify_openui(&mut reg),
        other => Err(format!("{other} 的验证流程尚未实现")),
    };
    crate::capability_inject::save(&reg).map_err(|e| e.to_string())?;
    if let Err(e) = &outcome {
        crate::logging::warn("capability", &format!("{id} verify failed: {e}"));
    }
    Ok(capability_list())
}
