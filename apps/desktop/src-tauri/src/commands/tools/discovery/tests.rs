use super::*;
use crate::commands::tools::tests::TempDir;
use minds_runtime_omp::mcp::{set_enabled_at, snapshot_at};
use minds_tool_system::{CallContext, RuleDecision, ToolContent, ToolRule};
use serde_json::json;

// Refuse startup without the exact argv (including a space and an empty
// argument) and configured environment. A second list on one client fails.
const SERVER: &str = r#"
const readline = require('node:readline');
if (process.argv[2] !== 'required arg' || process.argv[3] !== '' ||
    process.env.MCP_FIXTURE !== 'ready') process.exit(7);
let listed = false;
readline.createInterface({ input: process.stdin }).on('line', line => {
    const { id, method, params } = JSON.parse(line);
    if (id === undefined) return;
    const send = (id, result) => console.log(JSON.stringify({jsonrpc: '2.0', id, result}));
    if (method === 'initialize') return send(id, {protocolVersion: '2024-11-05'});
    if (method === 'tools/list') {
        if (listed) process.exit(8);
        listed = true;
        return send(id, {tools:[{ name: 'echo', inputSchema: {
            type:'object', properties:{text:{type:'string'}}, required:['text']
        }}]});
    }
    if (method !== 'tools/call' || params.name !== 'echo' || !listed) process.exit(9);
    send(id - 1, {content:[{type:'text', text:'stale'}]});
    const text = params.arguments.text;
    send(id, {isError: text === 'error', content:[{type:'text', text:process.argv[4] + text}]});
});
"#;

#[test]
fn stdio_discovery_calls_once_disables_and_restarts_with_new_args() {
    let dir = TempDir::new();
    let path = dir.0.join("mcp.json");
    std::fs::write(dir.0.join("stdio fixture.cjs"), SERVER).unwrap();
    let config = |prefix: &str| {
        let local = json!({
            "command":"node","args":["stdio fixture.cjs","required arg","",prefix],
            "env":{"MCP_FIXTURE":"ready"},"cwd":dir.0,"timeout":4000.0
        });
        let doc = json!({"mcpServers":{
            "demo":local, "second":local,"remote":{"type":"http","url":"https://example.test"},
            "unused":{"command":"not-a-real-command","enabled":false}
        }});
        std::fs::write(&path, doc.to_string()).unwrap();
    };
    config("first:");
    assert_eq!(snapshot_at(&path).unwrap().servers.len(), 4);
    let state = crate::tool_system::build();
    let gateway = &state.gateway.0;
    let before = gateway.registry().lock().unwrap().len();
    let discover = || refresh(&path, gateway, &state.mcp);
    assert_eq!(discover().unwrap(), 2);
    assert_eq!(gateway.registry().lock().unwrap().len(), before + 2);
    let id = "mcp_demo_echo";
    assert_eq!(gateway.manifest(id).unwrap().execution.timeout_ms, 4000);
    let call = |args| {
        gateway
            .invoke(id, args, &CallContext::manual("test"))
            .map(|outcome| outcome.into_result())
    };
    assert!(
        !call(json!({"text":"needs permission"}))
            .unwrap()
            .is_success()
    );
    gateway.permissions().write().unwrap().add_rule(ToolRule {
        pattern: id.into(),
        decision: RuleDecision::Allow,
        reason: None,
    });
    assert!(!call(json!({})).unwrap().is_success());
    let echo = || {
        let result = call(json!({"text":"hello"})).unwrap();
        let ToolContent::Json { data } = &result.content[0] else {
            panic!("{result:?}")
        };
        data["content"][0]["text"].clone()
    };
    assert_eq!(echo(), "first:hello");
    assert!(!call(json!({"text":"error"})).unwrap().is_success());
    set_enabled_at(&path, "demo", false).unwrap();
    assert!(matches!(
        call(json!({"text":"disabled"})),
        Err(ToolError::PermissionDenied(_))
    ));
    assert_eq!(discover().unwrap(), 1);
    assert!(gateway.manifest(id).is_err());
    assert!(gateway.manifest("mcp_second_echo").is_ok());
    config("again:");
    assert_eq!(discover().unwrap(), 2);
    assert_eq!(echo(), "again:hello");
    std::fs::write(
        &path,
        r#"{"mcpServers":{"broken":{"command":"minds-nonexistent-mcp-test"}}}"#,
    )
    .unwrap();
    assert!(discover().unwrap_err().contains("broken"));
    assert_eq!(gateway.registry().lock().unwrap().len(), before);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(discover().unwrap(), 0);
}

#[test]
fn launch_data_uses_settings_precedence_and_stays_out_of_snapshots() {
    let dir = TempDir::new();
    let path = dir.0.join("mcp.json");
    let document = json!({
        "mcpServers": {
            "off": {"command":"skip", "enabled":false},
            "both": {"command":"skip"},
            "remote":{"type":"sse","url":"https://example.test"},
            "local": {"command":"node", "args":["a b", "", "--mode"], "enabled":false,
                "env":{"LABEL":"local-only"}, "timeout":1234.0}
        },
        "enabledServers":["both","local"], "disabledServers":["both"]
    });
    std::fs::write(&path, document.to_string()).unwrap();
    let launches = stdio_servers_at(&path).unwrap();
    assert_eq!(launches.len(), 1);
    let local = &launches[0];
    assert_eq!(local.name, "local");
    assert_eq!(local.args, ["a b", "", "--mode"]);
    assert_eq!(local.env["LABEL"], "local-only");
    assert_eq!(local.timeout_ms, Some(1234.0));
    let display = serde_json::to_string(&snapshot_at(&path).unwrap()).unwrap();
    assert!(!display.contains("local-only") && !display.contains("--mode"));
}

#[test]
fn bad_launch_data_never_defaults_to_running_with_empty_args() {
    let dir = TempDir::new();
    let path = dir.0.join("mcp.json");
    for invalid in [
        json!(null),
        json!([]),
        json!({"mcpServers":[]}),
        json!({"mcpServers":{"s":{"command":"cmd","args":["one",2]}}}),
        json!({"mcpServers":{"s":{"command":"cmd","enabled":"false"}}}),
        json!({"mcpServers":{"s":{"command":"cmd","env":{"bad=name":"x"}}}}),
        json!({"mcpServers":{"s":{"command":"cmd"}},"disabledServers":"s"}),
    ] {
        std::fs::write(&path, invalid.to_string()).unwrap();
        assert!(stdio_servers_at(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid.to_string());
    }
    let _ = std::fs::remove_file(&path);
    assert!(stdio_servers_at(&path).unwrap().is_empty());
}
