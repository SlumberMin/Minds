use super::*;
use serde_json::json;

fn temp_path(label: &str) -> PathBuf {
    let pid = std::process::id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("minds-mcp-{label}-{pid}-{now}.json"))
}

fn write_json(path: &Path, value: Value) {
    std::fs::write(path, serde_json::to_string(&value).expect("serialises")).expect("writes");
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("reads")).expect("valid json")
}

fn patch(value: Value) -> Map<String, Value> {
    value.as_object().expect("server patch").clone()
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
    let original = json!({
        "$schema": "https://example.test/schema.json",
        "mcpServers": {
            "keep": { "command": "keep-cmd", "futureField": { "nested": true } }
        },
        "futureTopLevel": [1, 2, 3]
    });
    write_json(&path, original.clone());

    let added = patch(json!({"command":"added-cmd"}));
    let snapshot = upsert_at(&path, "added".into(), added).expect("upserts");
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
        json!({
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
    let patch = patch(json!({"type":"stdio","command":"new-cmd"}));
    upsert_at(&path, "s".to_string(), patch).expect("upserts");

    let after = read_json(&path);
    let entry = &after["mcpServers"]["s"];
    assert_eq!(entry["command"], "new-cmd");
    assert_eq!(entry["args"], json!(["-y", "srv"]));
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
        json!({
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

    let patch = patch(json!({"type":"http","url":"https://new.test/mcp"}));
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
        json!({
            "mcpServers": {
                "s": { "command": "cmd", "args": ["-y", "srv"], "env": { "A": "1" } }
            }
        }),
    );

    let patch = patch(json!({"type":"stdio","command":"cmd","args":[],"env":{}}));
    upsert_at(&path, "s".to_string(), patch).expect("upserts");

    let after = read_json(&path);
    let entry = &after["mcpServers"]["s"];
    assert_eq!(entry["args"], json!([]));
    assert_eq!(entry["env"], json!({}));
    let _ = std::fs::remove_file(path);
}

#[test]
fn switching_transport_drops_fields_of_the_old_one() {
    let path = temp_path("switch-transport");
    write_json(
        &path,
        json!({
            "mcpServers": {
                "s": { "command": "cmd", "args": ["-y"], "env": { "A": "1" } }
            }
        }),
    );

    let patch = patch(json!({"type":"http","url":"https://new.test/mcp"}));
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
        json!({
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
        json!({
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
        json!({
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
    let bad = patch(json!({"type":"http"}));
    assert!(matches!(
        upsert_at(&path, "remote".to_string(), bad),
        Err(McpError::InvalidServer(_))
    ));
    assert!(!path.exists());
}

#[test]
fn describe_honours_the_denylist_precedence() {
    let document = json!({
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
    let document = json!({
        "mcpServers": { "remote": { "type": "http", "url": "https://example.test/mcp" } }
    });
    let object = document.as_object().expect("object");
    let server = describe("remote", &document["mcpServers"]["remote"], object);
    assert_eq!(server.transport, "http");
    assert_eq!(server.target, "https://example.test/mcp");
    assert!(server.enabled);
}
