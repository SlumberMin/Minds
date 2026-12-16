//! Read-only probes for managed HTTP MCP servers. Never send a
//! stored credential to an address supplied by configuration or a redirect.

use std::time::Duration;

use minds_capability::{Check, Registry};
use reqwest::{Client, RequestBuilder};
use serde_json::{Map, Value, json};

use super::record;

pub(super) const CONTEXT7_URL: &str = "https://mcp.context7.com/mcp/oauth";
const ANYSEARCH_URL: &str = "https://api.anysearch.com/mcp";
const CLIENT_HEADER: &str = "X-Anysearch-Client";
const CLIENT_VALUE: &str = "mcp/1.0.0";
const PROTOCOL: &str = "2025-06-18";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Provider {
    Context7,
    AnySearch,
    Hindsight,
}

impl Provider {
    pub(super) fn for_id(id: &str) -> Option<Self> {
        match id {
            "context7" => Some(Self::Context7),
            "anysearch" => Some(Self::AnySearch),
            "hindsight" => Some(Self::Hindsight),
            _ => None,
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Context7 => "context7",
            Self::AnySearch => "anysearch",
            Self::Hindsight => "hindsight",
        }
    }

    pub(super) fn url(self) -> &'static str {
        match self {
            Self::Context7 => CONTEXT7_URL,
            Self::AnySearch => ANYSEARCH_URL,
            Self::Hindsight => "http://127.0.0.1:8888/mcp/default/",
        }
    }

    pub(super) fn config(self) -> Map<String, Value> {
        let headers = match self {
            Self::Context7 => json!({ "Authorization": "Bearer ${MINDS_PROVIDER_CONTEXT7_TOKEN}" }),
            Self::AnySearch => json!({ CLIENT_HEADER: CLIENT_VALUE }),
            Self::Hindsight => json!({}),
        };
        Map::from_iter([
            ("type".into(), json!("http")),
            ("url".into(), json!(self.url())),
            ("headers".into(), headers),
        ])
    }

    fn tools(self) -> &'static [&'static str] {
        match self {
            Self::Context7 => &["resolve-library-id", "query-docs"],
            Self::AnySearch => &["search"],
            Self::Hindsight => &["retain", "recall", "reflect", "list_memories"],
        }
    }

    fn probe(self) -> Value {
        match self {
            Self::Context7 => json!({"name":"resolve-library-id","arguments":{
                "libraryName":"react", "query":"How does React useState work?"
            }}),
            Self::AnySearch => json!({"name":"search","arguments":{"query":"Tauri 2 release"}}),
            Self::Hindsight => json!({"name":"list_memories","arguments":{"limit":1}}),
        }
    }

    pub(super) async fn verify(self, reg: &mut Registry) -> Result<(), String> {
        self.probe_at(reg, self.url(), || {
            minds_credential::read(&minds_credential::provider_target(self.id()))
        })
        .await
    }

    // The caller has already checked the installed server and its effective
    // enabled flag. The actual handshake is part of RuntimeLoadable.
    pub(super) async fn probe_at(
        self,
        reg: &mut Registry,
        url: &str,
        token: impl FnOnce() -> Option<String>,
    ) -> Result<(), String> {
        let id = self.id();
        let connection = async {
            let mut client = Mcp::new(self, url, token)?;
            client.initialize().await?;
            Ok::<_, String>(client)
        }
        .await;
        record(
            reg,
            id,
            Check::RuntimeLoadable,
            connection.as_ref().map(|_| ()).map_err(Clone::clone),
        )?;
        let mut client = connection?;
        let tools = client.call("tools/list", json!({})).await.and_then(|list| {
            let tools = list["tools"].as_array().ok_or("未收到有效的工具列表。")?;
            for &name in self.tools() {
                if !tools.iter().any(|t| t["name"].as_str() == Some(name)) {
                    return Err(format!("缺少工具 {name}，请检查服务版本。"));
                }
            }
            Ok(())
        });
        record(reg, id, Check::ToolsAvailable, tools)?;
        let live = client
            .call("tools/call", self.probe())
            .await
            .and_then(|result| {
                if result
                    .get("isError")
                    .is_some_and(|flag| flag.as_bool() != Some(false))
                {
                    return Err("只读测试调用返回错误，请检查授权和服务额度。".into());
                }
                if !result["content"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["type"] == "text"
                            && item["text"]
                                .as_str()
                                .is_some_and(|text| !text.trim().is_empty())
                    })
                }) {
                    return Err("只读测试未返回有效内容。".into());
                }
                Ok(())
            });
        record(reg, id, Check::LiveTest, live)
    }
}

struct Mcp<'a> {
    http: Client,
    url: &'a str,
    session: Option<String>,
    next: u64,
}

impl<'a> Mcp<'a> {
    fn new(
        provider: Provider,
        url: &'a str,
        token: impl FnOnce() -> Option<String>,
    ) -> Result<Self, String> {
        use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
        let mut headers = HeaderMap::new();
        match provider {
            Provider::Hindsight => {}
            Provider::Context7 => {
                let token = token()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("未找到 Context7 授权，请重新安装。")?;
                let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
                    .map_err(|_| "Context7 授权无效，请重新安装。")?;
                value.set_sensitive(true);
                headers.insert(AUTHORIZATION, value);
            }
            Provider::AnySearch => {
                headers.insert(CLIENT_HEADER, HeaderValue::from_static(CLIENT_VALUE));
            }
        }
        let mut builder = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .default_headers(headers);
        if url.starts_with("http://127.0.0.1:") {
            builder = builder.no_proxy();
        }
        let http = builder.build().map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            url,
            session: None,
            next: 0,
        })
    }

    fn request(&self) -> RequestBuilder {
        let mut req = self
            .http
            .post(self.url)
            .header("Accept", "application/json, text/event-stream");
        if self.next > 0 {
            req = req.header("MCP-Protocol-Version", PROTOCOL);
        }
        if let Some(session) = &self.session {
            req = req.header("Mcp-Session-Id", session);
        }
        req
    }

    async fn initialize(&mut self) -> Result<(), String> {
        let result = self
            .call(
                "initialize",
                json!({
                    "protocolVersion":PROTOCOL,"capabilities":{},
                    "clientInfo":{"name":"minds","version":env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        if result["protocolVersion"] != PROTOCOL || !result["capabilities"]["tools"].is_object() {
            return Err("服务器未协商兼容的工具协议。".into());
        }
        let request = self
            .request()
            .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        send(request).await?;
        Ok(())
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let request = self.request();
        self.next += 1;
        let body = json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params});
        let response = send(request.json(&body)).await?;
        if let Some(s) = response
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            self.session = Some(s.to_owned());
        }
        read_reply(response, self.next).await
    }
}

async fn send(request: RequestBuilder) -> Result<reqwest::Response, String> {
    let resp = request.send().await.map_err(|e| {
        if e.is_timeout() {
            "连接服务超时，请重试。"
        } else {
            "无法连接服务，请检查网络。"
        }
    })?;
    match resp.status().as_u16() {
        200..=299 => Ok(resp),
        401 | 403 => Err("授权无效或已过期，请重新安装。".into()),
        429 => Err("服务请求已达限额，请稍后重试。".into()),
        code => Err(format!("服务请求失败（HTTP {code}）。")),
    }
}

const INVALID_REPLY: &str = "未收到与请求匹配的有效回复。";

// The stream may outlive this call. Stop at the matching event, including
// when metadata, progress updates and the final result arrive in one chunk.
async fn read_reply(mut response: reqwest::Response, id: u64) -> Result<Value, String> {
    const MAX: usize = 2 * 1024 * 1024;
    let stream = response
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .is_some_and(|s| s.starts_with("text/event-stream"));
    if !stream {
        return parse_reply(&super::read_body(response, MAX).await?, id)?
            .ok_or_else(|| INVALID_REPLY.into());
    }
    let mut bytes = Vec::new();
    let mut offset = 0;
    let mut event = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "读取服务回复失败，请重试。")?
    {
        if chunk.len() > MAX - bytes.len() {
            return Err("服务回复过大，已停止读取。".into());
        }
        let start = bytes.len();
        bytes.extend_from_slice(&chunk);
        for (i, &ch) in chunk.iter().enumerate() {
            if ch != b'\n' {
                continue;
            }
            let line = &bytes[offset..start + i];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            offset = start + i + 1;
            if let Some(data) = line.strip_prefix(b"data:") {
                event.extend_from_slice(data);
                event.push(b'\n');
            } else if line.is_empty() && !event.is_empty() {
                if let Some(value) = parse_reply(&event, id)? {
                    return Ok(value);
                }
                event.clear();
            }
        }
    }
    Err(INVALID_REPLY.into())
}

// A provider's free-form error body may echo credentials or queries.
fn parse_reply(bytes: &[u8], id: u64) -> Result<Option<Value>, String> {
    let mut value: Value = serde_json::from_slice(bytes).map_err(|_| INVALID_REPLY)?;
    if value["jsonrpc"] != "2.0" || value["id"].as_u64() != Some(id) {
        return Ok(None);
    }
    if value.get("error").is_some() {
        return Err("服务拒绝了验证请求，请检查授权或稍后重试。".into());
    }
    if !value["result"].is_object() {
        return Err(INVALID_REPLY.into());
    }
    Ok(Some(value["result"].take()))
}

#[cfg(test)]
mod tests;
