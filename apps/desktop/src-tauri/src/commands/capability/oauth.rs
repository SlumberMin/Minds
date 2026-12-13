//! Context7's public OAuth client uses dynamic registration and PKCE S256.
//! Only the one-use PKCE pair comes from Web Crypto. The code and token
//! never enter the renderer, the registry or a diagnostic message.

mod callback;

use std::future::poll_fn;
use std::net::TcpListener;
use std::sync::Mutex;
use std::task::Poll;
use std::time::Duration;

use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::async_runtime::{Sender, channel, spawn_blocking};

const METADATA: &str = "https://mcp.context7.com/.well-known/oauth-authorization-server";
const WAIT: Duration = Duration::from_secs(120);
const CANCELLED: &str = "已取消 Context7 安装，可重新安装。";

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Request {
    Start {
        request_id: String,
        verifier: String,
        challenge: String,
    },
    Cancel {
        request_id: String,
    },
}

struct Pending {
    id: String,
    cancel: Sender<()>,
}

static ACTIVE: Mutex<Option<Pending>> = Mutex::new(None);

struct Registration<'a>(&'a Mutex<Option<Pending>>);

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

pub(super) fn cancel(id: &str) -> Result<(), String> {
    cancel_in(&ACTIVE, id)
}

fn cancel_in(slot: &Mutex<Option<Pending>>, id: &str) -> Result<(), String> {
    let guard = slot.lock().map_err(|e| e.to_string())?;
    let active = guard
        .as_ref()
        .filter(|p| p.id == id)
        .ok_or("没有匹配的待处理安装请求。")?;
    active
        .cancel
        .try_send(())
        .map_err(|_| "安装已结束或正在取消。".into())
}

// One cancellation source covers authorization discovery, the browser wait
// and the token exchange. Dropping the receiver also stops the socket worker.
async fn cancellable<F: Future<Output = Result<String, String>>>(
    slot: &Mutex<Option<Pending>>,
    id: String,
    run: impl FnOnce(Sender<()>) -> F,
) -> Result<String, String> {
    let (cancel, mut receiver) = channel(1);
    {
        let mut guard = slot.lock().map_err(|e| e.to_string())?;
        if guard.is_some() {
            return Err("另一个 Context7 安装正在进行。".into());
        }
        *guard = Some(Pending {
            id,
            cancel: cancel.clone(),
        });
    }
    let registration = Registration(slot);
    let mut future = std::pin::pin!(run(cancel));
    let result = poll_fn(|cx| {
        if receiver.poll_recv(cx).is_ready() {
            Poll::Ready(Err(CANCELLED.into()))
        } else {
            future.as_mut().poll(cx)
        }
    })
    .await;
    // A concurrent cancel acknowledged before unregistering wins over completion.
    drop(registration);
    if receiver.try_recv().is_ok() {
        return Err(CANCELLED.into());
    }
    result
}

pub(super) async fn authorize(request: Option<Request>) -> Result<String, String> {
    let Some(Request::Start {
        request_id,
        verifier,
        challenge,
    }) = request
    else {
        return Err("请从能力中心重新发起 Context7 授权。".into());
    };
    let base64url = |s: &str| {
        s.len() == 43
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    };
    if uuid::Uuid::parse_str(&request_id).is_err()
        || !base64url(&verifier)
        || !base64url(&challenge)
    {
        return Err("授权请求格式有误，请重试。".into());
    }
    cancellable(&ACTIVE, request_id, |signal| {
        flow(verifier, challenge, signal)
    })
    .await
}

async fn send(request: reqwest::RequestBuilder, stage: &str) -> Result<Value, String> {
    let response = request.send().await.map_err(|e| {
        if e.is_timeout() {
            format!("{stage}超时，请重试。")
        } else {
            format!("{stage}连接失败，请检查网络。")
        }
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "{stage}失败（HTTP {}），请重试。",
            response.status()
        ));
    }
    let bytes = super::read_body(response, 64 * 1024).await?;
    serde_json::from_slice(&bytes).map_err(|_| format!("{stage}回复无效。"))
}

fn endpoint(metadata: &Value, key: &str) -> Result<Url, String> {
    metadata[key]
        .as_str()
        .and_then(|s| Url::parse(s).ok())
        .filter(|url| {
            url.scheme() == "https"
                && matches!(
                    url.host_str(),
                    Some("clerk.context7.com" | "mcp.context7.com")
                )
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none()
        })
        .ok_or_else(|| format!("无法确认 Context7 授权地址（{key}）。"))
}

struct Endpoints {
    auth: Url,
    token: Url,
    register: Url,
    issuer: String,
}

async fn flow(verifier: String, challenge: String, signal: Sender<()>) -> Result<String, String> {
    let http = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let metadata = send(http.get(METADATA), "读取 Context7 授权信息").await?;
    let endpoints = Endpoints {
        auth: endpoint(&metadata, "authorization_endpoint")?,
        token: endpoint(&metadata, "token_endpoint")?,
        register: endpoint(&metadata, "registration_endpoint")?,
        issuer: metadata["issuer"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Context7 未提供授权方信息。")?
            .to_owned(),
    };
    grant(
        &http,
        endpoints,
        verifier,
        challenge,
        signal,
        super::open_browser,
    )
    .await
}

async fn grant(
    http: &Client,
    endpoints: Endpoints,
    verifier: String,
    challenge: String,
    signal: Sender<()>,
    open: impl FnOnce(&str) -> Result<(), String>,
) -> Result<String, String> {
    let Endpoints {
        mut auth,
        token,
        register,
        issuer,
    } = endpoints;
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| format!("无法监听本机授权回调：{e}"))?;
    let redirect = format!(
        "http://{}/callback",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let client = send(
        http.post(register).json(&json!({
            "client_name":"Minds Desktop",
            "redirect_uris":[redirect],
            "grant_types":["authorization_code"],
            "response_types":["code"],
            "token_endpoint_auth_method":"none"
        })),
        "注册 Context7 客户端",
    )
    .await?;
    let client_id = client["client_id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 1024)
        .ok_or("Context7 未返回客户端标识。")?;
    let state = uuid::Uuid::new_v4().to_string();
    auth.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("resource", super::remote::CONTEXT7_URL),
    ]);
    open(auth.as_str())?;
    let code = spawn_blocking(move || {
        callback::wait(listener, &state, &issuer, WAIT, || signal.is_closed())
    })
    .await
    .map_err(|e| format!("等待授权失败：{e}"))??;
    let result = send(
        http.post(token).form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("redirect_uri", &redirect),
            ("code", &code),
            ("code_verifier", &verifier),
            ("resource", super::remote::CONTEXT7_URL),
        ]),
        "获取 Context7 授权",
    )
    .await?;
    result["access_token"]
        .as_str()
        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_graphic()))
        .map(str::to_owned)
        .ok_or_else(|| "未收到有效的 Context7 授权，请重试。".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_only_matches_the_active_attempt_and_releases_it_for_retry() {
        tauri::async_runtime::block_on(async {
            let slot = Mutex::new(None);
            let err = cancellable(&slot, "attempt".into(), |_| async {
                assert!(cancel_in(&slot, "stale").is_err());
                cancel_in(&slot, "attempt").expect("signal");
                std::future::pending().await
            })
            .await
            .expect_err("cancelled");
            assert_eq!(err, CANCELLED);
            assert!(cancel_in(&slot, "attempt").is_err());
            let retried = cancellable(&slot, "retry".into(), |_| async { Ok("ok".into()) }).await;
            assert_eq!(retried, Ok("ok".into()));
        });
    }

    #[test]
    fn discovery_never_redirects_a_grant_to_an_untrusted_host() {
        for url in [
            "http://clerk.context7.com",
            "https://clerk.context7.com.example.com",
            "file:///token",
        ] {
            assert!(endpoint(&json!({"url":url}), "url").is_err());
        }
        assert!(
            endpoint(
                &json!({"url":"https://clerk.context7.com/oauth/token"}),
                "url"
            )
            .is_ok()
        );
    }
}

#[cfg(test)]
mod grant_test;
