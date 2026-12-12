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
    let value: Value =
        serde_json::from_str(&raw).map_err(|error| McpError::Malformed(error.to_string()))?;
    let object = value
        .as_object()
        .cloned()
        .ok_or_else(|| McpError::Malformed("顶层不是对象".to_string()))?;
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

fn string_list(document: &Map<String, Value>, key: &str) -> Vec<String> {
    document
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// One server entry, or the reason it cannot be shown.
fn describe(name: &str, value: &Value, document: &Map<String, Value>) -> McpServer {
    let transport = value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("stdio")
        .to_string();
    let target = match transport.as_str() {
        "http" | "sse" => value
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => value
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    };
    // The denylist wins over everything, matching OMP's precedence.
    let denied = string_list(document, "disabledServers").contains(&name.to_string());
    let allowed = string_list(document, "enabledServers").contains(&name.to_string());
    let flag = value
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    McpServer {
        name: name.to_string(),
        transport,
        target,
        enabled: !denied && (allowed || flag),
    }
}

/// Build the display snapshot from a parsed document.
fn build_snapshot(path: &Path, document: &Map<String, Value>, exists: bool) -> McpSnapshot {
    let mut servers: Vec<McpServer> = document
        .get("mcpServers")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(name, value)| {
                    value.as_object().map(|_| describe(name, value, document))
                })
                .collect()
        })
        .unwrap_or_default();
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
    let path = config_path().ok_or_else(|| McpError::Io("无法确定用户目录".to_string()))?;
    snapshot_at(&path)
}

/// Add or update one server, merging only the fields the caller supplies.
///
/// The settings form knows a server's name, transport and target, but not its
/// arguments, environment, headers or fields added by a newer OMP. Replacing
/// the whole entry would silently erase those on every edit — and could flip
/// an entry's own `enabled: false` back on. So only keys present in `patch`
/// are overwritten; an empty array or object in the patch is a deliberate
/// clear. Switching transport drops the old transport's exclusive fields.
/// Serializes mcp.json read-modify-write cycles in this process; without
// it two settings-page operations can interleave and lose an update.
static MCP_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
        .unwrap_or("stdio")
        .to_string();
    let kind = patch
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or(&old_kind)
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
    for (key, value) in patch {
        merged.insert(key, value);
    }

    let usable = match kind.as_str() {
        "stdio" => merged
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(|command| !command.is_empty()),
        "http" | "sse" => merged
            .get("url")
            .and_then(Value::as_str)
            .is_some_and(|url| !url.is_empty()),
        _ => false,
    };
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
    let path = config_path().ok_or_else(|| McpError::Io("无法确定用户目录".to_string()))?;
    upsert_at(&path, name, server)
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
    let path = config_path().ok_or_else(|| McpError::Io("无法确定用户目录".to_string()))?;
    remove_at(&path, name)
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
    let target = if enabled {
        "enabledServers"
    } else {
        "disabledServers"
    };
    let other = if enabled {
        "disabledServers"
    } else {
        "enabledServers"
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
    let path = config_path().ok_or_else(|| McpError::Io("无法确定用户目录".to_string()))?;
    set_enabled_at(&path, name, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(label: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "minds-mcp-{label}-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        path
    }

    fn write_json(path: &Path, value: Value) {
        std::fs::write(path, serde_json::to_string(&value).expect("serialises")).expect("writes");
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).expect("reads")).expect("valid json")
    }

    fn server(command: &str) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("command".to_string(), Value::String(command.to_string()));
        map
    }

    #[test]
    fn names_follow_the_omp_schema() {
        assert!(valid_name("filesystem"));
        assert!(valid_name("my.server-1"));
        assert!(!valid_name(""));
        assert!(!valid_name("bad name"));
        assert!(!valid_name(&"x".repeat(101)));
    }

    #[test]
    fn a_missing_file_is_an_empty_snapshot() {
        let path = temp_path("missing");
        let (document, exists) = read_document(&path).expect("reads");
        assert!(document.is_empty());
        assert!(!exists);
    }

    #[test]
    fn malformed_json_is_reported_not_overwritten() {
        let path = temp_path("bad");
        std::fs::write(&path, "{ not json").expect("writes");
        assert!(matches!(read_document(&path), Err(McpError::Malformed(_))));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn writing_preserves_unknown_fields() {
        let path = temp_path("merge");
        let original = serde_json::json!({
            "$schema": "https://example.test/schema.json",
            "mcpServers": {
                "keep": { "command": "keep-cmd", "futureField": { "nested": true } }
            },
            "futureTopLevel": [1, 2, 3]
        });
        write_json(&path, original.clone());

        let snapshot = upsert_at(&path, "added".to_string(), server("added-cmd")).expect("upserts");
        assert_eq!(snapshot.servers.len(), 2);

        let after = read_json(&path);
        assert_eq!(after["$schema"], original["$schema"]);
        assert_eq!(after["futureTopLevel"], original["futureTopLevel"]);
        assert_eq!(
            after["mcpServers"]["keep"]["futureField"],
            original["mcpServers"]["keep"]["futureField"]
        );
        assert_eq!(after["mcpServers"]["added"]["command"], "added-cmd");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn editing_a_stdio_server_keeps_unsubmitted_fields() {
        let path = temp_path("edit-stdio");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": {
                    "s": {
                        "command": "old-cmd",
                        "args": ["-y", "srv"],
                        "env": { "TOKEN": "secret" },
                        "enabled": false,
                        "futureField": { "nested": true }
                    }
                },
                "futureTopLevel": 7
            }),
        );

        // A form that only edits the command must not erase args, env, the
        // entry's own enabled flag, or fields this version does not know.
        let mut patch = Map::new();
        patch.insert("type".to_string(), Value::String("stdio".to_string()));
        patch.insert("command".to_string(), Value::String("new-cmd".to_string()));
        upsert_at(&path, "s".to_string(), patch).expect("upserts");

        let after = read_json(&path);
        let entry = &after["mcpServers"]["s"];
        assert_eq!(entry["command"], "new-cmd");
        assert_eq!(entry["args"], serde_json::json!(["-y", "srv"]));
        assert_eq!(entry["env"]["TOKEN"], "secret");
        assert_eq!(entry["enabled"], false);
        assert_eq!(entry["futureField"]["nested"], true);
        assert_eq!(after["futureTopLevel"], 7);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn editing_an_http_server_keeps_headers_and_unknown_fields() {
        let path = temp_path("edit-http");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": {
                    "remote": {
                        "type": "http",
                        "url": "https://old.test/mcp",
                        "headers": { "Authorization": "Bearer secret" },
                        "timeout": 30000.0,
                        "futureField": 1
                    }
                }
            }),
        );

        let mut patch = Map::new();
        patch.insert("type".to_string(), Value::String("http".to_string()));
        patch.insert(
            "url".to_string(),
            Value::String("https://new.test/mcp".to_string()),
        );
        // No headers in the patch: the credential stays in the host file.
        upsert_at(&path, "remote".to_string(), patch).expect("upserts");

        let after = read_json(&path);
        let entry = &after["mcpServers"]["remote"];
        assert_eq!(entry["url"], "https://new.test/mcp");
        assert_eq!(entry["headers"]["Authorization"], "Bearer secret");
        assert_eq!(entry["timeout"], 30000.0);
        assert_eq!(entry["futureField"], 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_empty_field_in_the_patch_explicitly_clears_it() {
        let path = temp_path("clear-field");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": {
                    "s": { "command": "cmd", "args": ["-y", "srv"], "env": { "A": "1" } }
                }
            }),
        );

        let mut patch = Map::new();
        patch.insert("type".to_string(), Value::String("stdio".to_string()));
        patch.insert("command".to_string(), Value::String("cmd".to_string()));
        patch.insert("args".to_string(), Value::Array(Vec::new()));
        patch.insert("env".to_string(), Value::Object(Map::new()));
        upsert_at(&path, "s".to_string(), patch).expect("upserts");

        let after = read_json(&path);
        let entry = &after["mcpServers"]["s"];
        assert_eq!(entry["args"], serde_json::json!([]));
        assert_eq!(entry["env"], serde_json::json!({}));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn switching_transport_drops_fields_of_the_old_one() {
        let path = temp_path("switch-transport");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": {
                    "s": { "command": "cmd", "args": ["-y"], "env": { "A": "1" } }
                }
            }),
        );

        let mut patch = Map::new();
        patch.insert("type".to_string(), Value::String("http".to_string()));
        patch.insert(
            "url".to_string(),
            Value::String("https://new.test/mcp".to_string()),
        );
        upsert_at(&path, "s".to_string(), patch).expect("upserts");

        let after = read_json(&path);
        let entry = &after["mcpServers"]["s"];
        assert_eq!(entry["type"], "http");
        assert_eq!(entry["url"], "https://new.test/mcp");
        assert!(entry.get("command").is_none());
        assert!(entry.get("args").is_none());
        assert!(entry.get("env").is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn remove_clears_the_allow_and_deny_lists() {
        let path = temp_path("remove");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": {
                    "a": { "command": "a-cmd" },
                    "b": { "command": "b-cmd" }
                },
                "disabledServers": ["a"],
                "enabledServers": ["a", "b"],
                "unknown": 42
            }),
        );

        let snapshot = remove_at(&path, "a").expect("removes");
        assert_eq!(snapshot.servers.len(), 1);
        assert_eq!(snapshot.servers[0].name, "b");

        let after = read_json(&path);
        assert!(after["mcpServers"].get("a").is_none());
        assert!(after["mcpServers"].get("b").is_some());
        assert_eq!(after["disabledServers"].as_array().expect("array").len(), 0);
        assert_eq!(after["enabledServers"].as_array().expect("array"), &["b"]);
        assert_eq!(after["unknown"], 42);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn disable_wins_over_an_allow_list_entry() {
        let path = temp_path("deny");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": { "s": { "command": "cmd" } },
                "enabledServers": ["s"]
            }),
        );

        let snapshot = set_enabled_at(&path, "s", false).expect("disables");
        assert!(!snapshot.servers[0].enabled);
        let after = read_json(&path);
        assert_eq!(after["disabledServers"].as_array().expect("array"), &["s"]);
        assert_eq!(after["enabledServers"].as_array().expect("array").len(), 0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn re_enable_clears_the_deny_list() {
        let path = temp_path("allow");
        write_json(
            &path,
            serde_json::json!({
                "mcpServers": { "s": { "command": "cmd" } },
                "disabledServers": ["s"]
            }),
        );

        let snapshot = set_enabled_at(&path, "s", true).expect("enables");
        assert!(snapshot.servers[0].enabled);
        let after = read_json(&path);
        assert_eq!(after["enabledServers"].as_array().expect("array"), &["s"]);
        assert_eq!(after["disabledServers"].as_array().expect("array").len(), 0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn setting_an_unknown_server_fails() {
        let path = temp_path("unknown");
        assert!(matches!(
            set_enabled_at(&path, "ghost", true),
            Err(McpError::InvalidServer(_))
        ));
    }

    #[test]
    fn upsert_rejects_an_invalid_server_shape() {
        let path = temp_path("shape");
        let mut bad = Map::new();
        bad.insert("type".to_string(), Value::String("http".to_string()));
        assert!(matches!(
            upsert_at(&path, "remote".to_string(), bad),
            Err(McpError::InvalidServer(_))
        ));
        assert!(!path.exists());
    }

    #[test]
    fn describe_honours_the_denylist_precedence() {
        let document = serde_json::json!({
            "mcpServers": { "s": { "command": "cmd", "enabled": true } },
            "disabledServers": ["s"],
            "enabledServers": ["s"]
        });
        let object = document.as_object().expect("object");
        let server = describe("s", &document["mcpServers"]["s"], object);
        assert!(!server.enabled);
        assert_eq!(server.transport, "stdio");
        assert_eq!(server.target, "cmd");
    }

    #[test]
    fn http_servers_show_their_url() {
        let document = serde_json::json!({
            "mcpServers": { "remote": { "type": "http", "url": "https://example.test/mcp" } }
        });
        let object = document.as_object().expect("object");
        let server = describe("remote", &document["mcpServers"]["remote"], object);
        assert_eq!(server.transport, "http");
        assert_eq!(server.target, "https://example.test/mcp");
        assert!(server.enabled);
    }
}
