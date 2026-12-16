//! Capability center (ADR-0030). Installation, runtime configuration and
//! verified availability are separate. No verification failure returns a list.

mod local;
mod oauth;
mod remote;
mod servers;

use minds_capability::{Check, Entry, Kind, Manifest, Registry, Status, catalog};
use remote::Provider;
use tauri::async_runtime::Mutex;

use crate::capability_inject;

static UPDATE: Mutex<()> = Mutex::const_new(());
const BUSY: &str = "正在修改其他能力，请稍后重试。";

fn manifest(id: &str) -> Result<Manifest, String> {
    if let Some(Status::Unsupported { reason }) = catalog::unsupported(id) {
        return Err(format!("不支持验证。{reason}"));
    }
    catalog::builtin()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("不支持验证此能力：{id}"))
}

fn save(reg: &Registry) -> Result<(), String> {
    capability_inject::save(reg).map_err(|e| format!("无法保存能力状态：{e}"))
}

/// Also usable by the session prompt path on a freshly loaded registry.
pub(crate) fn reconcile_runtime(reg: &mut Registry) {
    servers::reconcile(reg, || {
        minds_runtime_omp::mcp::snapshot().map_err(|e| e.to_string())
    });
}

#[tauri::command]
pub fn capability_list() -> Result<Vec<Entry>, String> {
    Ok(present(capability_inject::load_for_update()?))
}

fn present(mut reg: Registry) -> Vec<Entry> {
    reconcile_runtime(&mut reg);
    reg.with_catalog()
}

#[tauri::command]
pub async fn capability_install(
    id: String,
    request: Option<oauth::Request>,
) -> Result<Vec<Entry>, String> {
    // A cancellation must bypass the writer guard held by the active install.
    if id != "context7" && request.is_some() {
        return Err("该能力不支持浏览器授权。".into());
    }
    if let Some(oauth::Request::Cancel { request_id }) = request {
        oauth::cancel(&request_id)?;
        return Ok(Vec::new());
    }
    let _guard = UPDATE.try_lock().map_err(|_| BUSY)?;
    let m = manifest(&id)?;
    let previous = capability_inject::load_for_update()?;
    if Provider::for_id(&id).is_some() {
        servers::preflight(&previous, &id, &servers::path()?)?;
    }
    let token = match id.as_str() {
        "context7" => Some(oauth::authorize(request).await?),
        // context-mode writes its stdio MCP config in servers::install; no
        // browser round-trip (its handshake was verified locally).
        "anysearch" | "context-mode" => None,
        // ego-lite downloads the pinned official bundle and runs its
        // install script (which itself may raise a UAC prompt).
        "ego-lite" => {
            tauri::async_runtime::spawn_blocking(local::install_ego_lite)
                .await
                .map_err(|e| format!("安装任务失败：{e}"))??;
            None
        }
        other => {
            let url = match other {
                "hindsight" => "https://docs.hindsight.ai/installation",
                _ => return Err(format!("{other} 的安装流程尚未实现")),
            };
            open_browser(url)?;
            None
        }
    };
    let persist = || {
        let path = (m.kind == Kind::Mcp).then(servers::path).transpose()?;
        persist_install(previous, m, path.as_deref(), save).map(present)
    };
    if let Some(token) = token {
        store_authorization(&token, persist)
    } else {
        persist()
    }
}

// Stage only an unverified entry before changing any external configuration.
// If the registry is unwritable, a fresh install must not leave an orphaned
// MCP server that a retry would mistake for a user's independent setup.
fn persist_install(
    previous: Registry,
    m: Manifest,
    path: Option<&std::path::Path>,
    persist: impl Fn(&Registry) -> Result<(), String>,
) -> Result<Registry, String> {
    let id = m.id.clone();
    let mut reg = previous.clone();
    reg.install(m).map_err(|e| e.to_string())?;
    persist(&reg)?;
    if let Some(path) = path {
        let disabled = |reg: &Registry| reg.get(&id).is_some_and(|e| e.status == Status::Disabled);
        let was_disabled = disabled(&reg);
        if let Err(error) = servers::install(&mut reg, &id, path) {
            return match persist(&previous) {
                Ok(()) => Err(error),
                Err(restore) => Err(format!("{error}。恢复原能力状态失败：{restore}")),
            };
        }
        if disabled(&reg) != was_disabled {
            persist(&reg)?;
        }
    }
    Ok(reg)
}

// If the MCP adapter or registry refuses a write, don't lose the previous
// authorization on a failed re-install.
fn store_authorization(
    token: &str,
    persist: impl FnOnce() -> Result<Vec<Entry>, String>,
) -> Result<Vec<Entry>, String> {
    let target = minds_credential::provider_target("context7");
    let previous = minds_credential::read(&target);
    minds_credential::write(&target, token).map_err(|e| format!("无法保存 Context7 授权：{e}"))?;
    persist().map_err(|error| {
        let result = match previous {
            Some(value) => minds_credential::write(&target, &value),
            None => minds_credential::delete(&target),
        };
        match result {
            Ok(()) => error,
            Err(e) => format!("{error}。恢复原有授权失败：{e}"),
        }
    })
}

fn open_browser(url: &str) -> Result<(), String> {
    // Never send the URL through a shell: OAuth query separators are shell
    // metacharacters on Windows.
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    minds_runtime::console::hide_window(&mut command)
        .arg(url)
        .spawn()
        .map_err(|e| format!("打开浏览器失败：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn capability_set_enabled(id: String, enabled: bool) -> Result<Vec<Entry>, String> {
    let _guard = UPDATE.try_lock().map_err(|_| BUSY)?;
    let m = manifest(&id)?;
    let mut reg = capability_inject::load_for_update()?;
    if reg.get(&id).is_none() {
        return Err("请先安装。".into());
    }
    if m.kind == Kind::Mcp {
        reg = servers::toggle(reg, &id, enabled, &servers::path()?, save)?;
    } else {
        reg.set_enabled(&id, enabled).map_err(|e| e.to_string())?;
        save(&reg)?;
    }
    Ok(present(reg))
}

fn record(
    reg: &mut Registry,
    id: &str,
    check: Check,
    result: Result<(), String>,
) -> Result<(), String> {
    reg.record(id, check, result.clone())
        .map_err(|e| e.to_string())?;
    result
}

async fn read_body(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "读取服务回复失败，请重试。")?
    {
        if chunk.len() > limit - bytes.len() {
            return Err("服务回复过大，已停止读取。".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn verify(reg: &mut Registry, m: &Manifest) -> Result<(), String> {
    let id = m.id.as_str();
    if m.kind == Kind::Mcp {
        record(reg, id, Check::Installed, servers::check(id))?;
    }
    match id {
        "anysearch" => Provider::AnySearch.verify(reg).await?,
        "context7" => Provider::Context7.verify(reg).await?,
        "ego-lite" | "context-mode" => {
            let check = if id == "ego-lite" {
                local::verify_ego_lite
            } else {
                local::verify_context_mode
            };
            let mut worker = reg.clone();
            let (updated, result) = tauri::async_runtime::spawn_blocking(move || {
                let result = check(&mut worker);
                (worker, result)
            })
            .await
            .map_err(|e| format!("执行本机验证失败：{e}"))?;
            *reg = updated;
            result?;
        }
        "hindsight" => local::verify_hindsight(reg).await?,
        _ => return Err("不支持验证此能力。".into()),
    }
    // The user can change MCP settings while the probe is in flight.
    if m.kind == Kind::Mcp
        && let Err(reason) = servers::check(id)
    {
        return record(reg, id, Check::RuntimeLoadable, Err(reason));
    }
    Ok(())
}

fn finish_verification(
    reg: &mut Registry,
    id: &str,
    result: Result<(), String>,
    persist: impl FnOnce(&Registry) -> Result<(), String>,
) -> Result<(), String> {
    let status = &reg.get(id).ok_or("请先安装。")?.status;
    let outcome = match (result, status) {
        (Ok(()), Status::Ready) => Ok(()),
        (_, Status::Failed { reason, .. }) => Err(reason.clone()),
        (other, _) => {
            let reason = other.err().unwrap_or_else(|| "验证步骤未全部完成。".into());
            record(reg, id, Check::RuntimeLoadable, Err(reason))
        }
    };
    persist(reg)?;
    outcome
}

#[tauri::command]
pub async fn capability_verify(id: String) -> Result<Vec<Entry>, String> {
    let _guard = UPDATE.try_lock().map_err(|_| BUSY)?;
    let m = manifest(&id)?;
    let mut reg = capability_inject::load_for_update()?;
    match reg.get(&id).map(|e| &e.status) {
        None | Some(Status::NotInstalled) => return Err("请先安装。".into()),
        Some(Status::Disabled) => return Err("请先启用此能力。".into()),
        Some(Status::Unsupported { reason }) => return Err(reason.clone()),
        _ => {}
    }
    // Clear old evidence before probing. An interrupted retry must never
    // inherit an earlier Ready or any partial passes from a different run.
    reg.set_enabled(&id, true).map_err(|e| e.to_string())?;
    save(&reg)?;
    let outcome = verify(&mut reg, &m).await;
    finish_verification(&mut reg, &id, outcome, save)?;
    Ok(present(reg))
}

#[cfg(test)]
mod mock_http;
#[cfg(test)]
mod tests;
