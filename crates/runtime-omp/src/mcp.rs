//! MCP server configuration, read and merged without starting Node.
//!
//! Unlike settings, MCP config has no `omp config` subcommand: `mcp.json` is
//! the interface. That makes writes dangerous — a naive rewrite would drop the
//! fields a newer OMP added, or a server another tool configured. The rule here
//! is therefore strict: **read the whole document, touch only the three keys we
//! own, write everything else back unchanged.**
//!
//! Scope is the user file `~/.omp/agent/mcp.json` only. The project file
//! `<cwd>/.omp/mcp.json` belongs to the project and Minds does not write it.
//! That keeps the blast radius of a bug to one file the user can delete.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The user-level MCP config path, matching `config_file::config_directory()`.
pub fn config_path() -> Option<PathBuf> {
    crate::config_file::config_directory().map(|directory| directory.join("mcp.json"))
}

/// A server as the settings page shows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub name: String,
    /// `stdio`, `http`, or `sse` (stdio is the default when `type` is absent).
    pub transport: String,
    /// The command (stdio) or URL (http/sse), never the whole config object.
    pub target: String,
    pub enabled: bool,
}

/// Everything the settings page needs, plus whether the file exists.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSnapshot {
    pub servers: Vec<McpServer>,
    /// Absolute path, so the UI can show where the file lives.
    pub path: String,
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpError {
    /// A name the OMP schema would reject: `^[a-zA-Z0-9_.-]{1,100}$`.
    InvalidName(String),
    /// The server shape is not one of stdio / http / sse.
    InvalidServer(String),
    /// Reading or writing the file failed.
    Io(String),
    /// The existing file is not a JSON object.
    Malformed(String),
}

impl std::fmt::Display for McpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName(name) => write!(formatter, "无效的服务器名称：{name}"),
            Self::InvalidServer(reason) => write!(formatter, "无效的服务器配置：{reason}"),
            Self::Io(reason) => write!(formatter, "读写 mcp.json 失败：{reason}"),
            Self::Malformed(reason) => write!(formatter, "mcp.json 不是有效的对象：{reason}"),
        }
    }
}

impl std::error::Error for McpError {}

/// Read a JSON object, treating a missing file as empty.
///
/// A malformed file is an error, not an empty config: silently writing over a
/// file we could not parse is exactly the data loss this module must avoid.
fn read_document(path: &Path) -> Result<(Map<String, Value>, bool), McpError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((Map::new(), false));
        }
        Err(error) => return Err(McpError::Io(error.to_string())),
    };
    let object = serde_json::from_str(&raw).map_err(|e| McpError::Malformed(e.to_string()))?;
    Ok((object, true))
}

/// Write through a temp file in the same directory, then rename.
///
/// A crash mid-write leaves the original intact. The temp name is fixed per
/// target because writes are serialised by the caller; a leftover temp from a
/// previous crash is overwritten, not accumulated.
fn write_document(path: &Path, document: &Map<String, Value>) -> Result<(), McpError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| McpError::Io(error.to_string()))?;
    }
    let json =
        serde_json::to_string_pretty(document).map_err(|error| McpError::Io(error.to_string()))?;
    let temp = path.with_extension(format!(
        "json.{}.tmp",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&temp, json).map_err(|error| McpError::Io(error.to_string()))?;
    std::fs::rename(&temp, path).map_err(|error| McpError::Io(error.to_string()))
}

/// Validate a server name against the OMP schema's `propertyNames` pattern.
fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=100).contains(&bytes.len())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

fn target_key(transport: &str) -> Option<&'static str> {
    match transport {
        "http" | "sse" => Some("url"),
        "stdio" => Some("command"),
        _ => None,
    }
}

/// Settings and discovery share transport defaults and denylist precedence.
fn describe(name: &str, value: &Value, document: &Map<String, Value>) -> McpServer {
    let transport = value["type"].as_str().unwrap_or("stdio");
    let target = value[target_key(transport).unwrap_or("command")]
        .as_str()
        .unwrap_or_default();
    let listed = |key: &str| {
        document
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().any(|item| item == name))
    };
    let flag = value["enabled"].as_bool().unwrap_or(true);
    McpServer {
        name: name.to_owned(),
        transport: transport.to_owned(),
        target: target.to_owned(),
        enabled: !listed("disabledServers") && (listed("enabledServers") || flag),
    }
}

/// Build the display snapshot from a parsed document.
fn build_snapshot(path: &Path, document: &Map<String, Value>, exists: bool) -> McpSnapshot {
    let mut servers = Vec::new();
    if let Some(map) = document.get("mcpServers").and_then(Value::as_object) {
        for (name, value) in map {
            if value.is_object() {
                servers.push(describe(name, value, document));
            }
        }
    }
    servers.sort_by(|left, right| left.name.cmp(&right.name));
    McpSnapshot {
        servers,
        path: path.to_string_lossy().to_string(),
        exists,
    }
}

/// Load and describe the user-level MCP config.
///
/// An unreadable file is reported rather than shown as empty: an empty list
/// would say there are no servers when in fact we could not look.
pub fn snapshot_at(path: &Path) -> Result<McpSnapshot, McpError> {
    let (document, exists) = read_document(path)?;
    Ok(build_snapshot(path, &document, exists))
}

pub fn snapshot() -> Result<McpSnapshot, McpError> {
    snapshot_at(&user_path()?)
}

fn user_path() -> Result<PathBuf, McpError> {
    config_path().ok_or_else(|| McpError::Io("无法确定用户目录".into()))
}

/// Host-only launch data. Never serialize arguments or the environment to the UI.
#[derive(PartialEq, serde::Deserialize)]
pub struct StdioServer {
    #[serde(skip)]
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    pub cwd: Option<PathBuf>,
    #[serde(rename = "timeout")]
    pub timeout_ms: Option<f64>,
}

/// Share the settings parser and enablement rules. A malformed list or flag
/// must never silently enable a child process.
pub fn stdio_servers_at(path: &Path) -> Result<Vec<StdioServer>, McpError> {
    let (document, _) = read_document(path)?;
    for key in ["enabledServers", "disabledServers"] {
        if let Some(list) = document.get(key)
            && !list
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string))
        {
            return Err(McpError::Malformed(format!("{key} 必须是字符串数组")));
        }
    }
    let Some(servers) = document.get("mcpServers") else {
        return Ok(Vec::new());
    };
    let map = servers
        .as_object()
        .ok_or_else(|| McpError::Malformed("mcpServers 不是对象".into()))?;
    let mut launches = Vec::new();
    for (name, entry) in map {
        let invalid = || McpError::InvalidServer(format!("{name} 的 stdio 启动配置无效"));
        if !entry.is_object()
            || entry.get("enabled").is_some_and(|v| !v.is_boolean())
            || entry.get("type").is_some_and(|v| !v.is_string())
        {
            return Err(invalid());
        }
        let server = describe(name, entry, &document);
        if !server.enabled || matches!(server.transport.as_str(), "http" | "sse") {
            continue;
        }
        if !valid_name(name) || server.transport != "stdio" || server.target.trim().is_empty() {
            return Err(invalid());
        }
        let mut launch: StdioServer =
            serde_json::from_value(entry.clone()).map_err(|_| invalid())?;
        if launch.command.contains('\0')
            || launch.args.iter().any(|arg| arg.contains('\0'))
            || launch
                .env
                .iter()
                .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
            || launch
                .timeout_ms
                .is_some_and(|ms| !(0.0..=u32::MAX as f64).contains(&ms))
        {
            return Err(invalid());
        }
        launch.name = server.name;
        launches.push(launch);
    }
    Ok(launches)
}

/// Serialize read-modify-write cycles to avoid losing concurrent edits.
static MCP_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Unsubmitted fields survive an edit. Empty arrays and objects explicitly
/// clear values. Switching transport drops the old transport's exclusive fields.
pub fn upsert_at(
    path: &Path,
    name: String,
    patch: Map<String, Value>,
) -> Result<McpSnapshot, McpError> {
    let _guard = MCP_WRITE_LOCK.lock().expect("mcp write lock");
    if !valid_name(&name) {
        return Err(McpError::InvalidName(name));
    }

    let (mut document, _) = read_document(path)?;
    let servers = document
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let map = servers
        .as_object_mut()
        .ok_or_else(|| McpError::Malformed("mcpServers 不是对象".to_string()))?;

    let mut merged = map
        .get(&name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let old_kind = merged
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("stdio");
    let kind = patch
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or(old_kind)
        .to_string();

    if old_kind != kind {
        if kind == "stdio" {
            merged.remove("url");
            merged.remove("headers");
        } else {
            merged.remove("command");
            merged.remove("args");
            merged.remove("env");
        }
    }
    merged.extend(patch);

    let usable = target_key(&kind)
        .and_then(|key| merged.get(key))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    if !usable {
        return Err(McpError::InvalidServer(format!(
            "{kind} 缺少 command 或 url"
        )));
    }

    // OMP's canonical stdio shape omits `type`. An entry's own `enabled` flag
    // belongs to another tool (or an older OMP); the form never sends one, so
    // merging leaves it exactly as it found it.
    if kind == "stdio" {
        merged.remove("type");
    }

    map.insert(name, Value::Object(merged));
    write_document(path, &document)?;
    snapshot_at(path)
}

pub fn upsert(name: String, server: Map<String, Value>) -> Result<McpSnapshot, McpError> {
    upsert_at(&user_path()?, name, server)
}

/// Remove one server and every list entry that refers to it.
pub fn remove_at(path: &Path, name: &str) -> Result<McpSnapshot, McpError> {
    let _guard = MCP_WRITE_LOCK.lock().expect("mcp write lock");
    let (mut document, _) = read_document(path)?;
    if let Some(map) = document
        .get_mut("mcpServers")
        .and_then(Value::as_object_mut)
    {
        map.remove(name);
    }
    for key in ["disabledServers", "enabledServers"] {
        if let Some(list) = document.get_mut(key).and_then(Value::as_array_mut) {
            list.retain(|item| item.as_str() != Some(name));
        }
    }
    write_document(path, &document)?;
    snapshot_at(path)
}

pub fn remove(name: &str) -> Result<McpSnapshot, McpError> {
    remove_at(&user_path()?, name)
}

/// Enable or disable a server through the allow/deny lists OMP already reads.
///
/// The deny list wins, so disabling removes the name from the allow list too —
/// otherwise a re-enable would appear to do nothing.
pub fn set_enabled_at(path: &Path, name: &str, enabled: bool) -> Result<McpSnapshot, McpError> {
    let _guard = MCP_WRITE_LOCK.lock().expect("mcp write lock");
    if !valid_name(name) {
        return Err(McpError::InvalidName(name.to_string()));
    }
    let (mut document, _) = read_document(path)?;
    if !document
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_some_and(|map| map.contains_key(name))
    {
        return Err(McpError::InvalidServer(format!("没有这个服务器：{name}")));
    }
    let (target, other) = if enabled {
        ("enabledServers", "disabledServers")
    } else {
        ("disabledServers", "enabledServers")
    };
    let list = document
        .entry(target)
        .or_insert_with(|| Value::Array(Vec::new()));
    let list = list
        .as_array_mut()
        .ok_or_else(|| McpError::Malformed(format!("{target} 不是数组")))?;
    if !list.iter().any(|item| item.as_str() == Some(name)) {
        list.push(Value::String(name.to_string()));
    }
    if let Some(other_list) = document.get_mut(other).and_then(Value::as_array_mut) {
        other_list.retain(|item| item.as_str() != Some(name));
    }
    write_document(path, &document)?;
    snapshot_at(path)
}

pub fn set_enabled(name: &str, enabled: bool) -> Result<McpSnapshot, McpError> {
    set_enabled_at(&user_path()?, name, enabled)
}

#[cfg(test)]
mod tests;
