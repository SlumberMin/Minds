use super::super::mock_http::MockHttp;
use super::*;
use minds_capability::{Status, catalog};
use std::io::Write;

fn probe_for(
    provider: Provider,
    tools: Value,
    live: Option<Value>,
) -> (Registry, Result<(), String>) {
    let socket = MockHttp::new();
    let url = format!("{}/mcp", socket.url());
    let server = std::thread::spawn(move || {
        let mut methods = vec![
            (
                "initialize",
                json!({"protocolVersion":PROTOCOL,"capabilities":{"tools":{}}}),
            ),
            ("notifications/initialized", Value::Null),
            ("tools/list", json!({"tools":tools})),
        ];
        if let Some(live) = live {
            methods.push(("tools/call", live));
        }
        for (method, result) in methods {
            let (mut stream, headers, bytes) = socket.request();
            match provider {
                Provider::Hindsight => {
                    assert!(!headers.contains("authorization:"));
                    assert!(!headers.contains("x-anysearch-client:"));
                }
                Provider::Context7 => {
                    assert!(headers.contains("authorization: bearer test-only\r\n"))
                }
                Provider::AnySearch => {
                    assert!(headers.contains("x-anysearch-client: mcp/1.0.0\r\n"));
                    assert!(!headers.contains("authorization:"));
                }
            }
            let input: Value = serde_json::from_slice(&bytes).expect("json");
            if method != "initialize" {
                assert!(headers.contains("mcp-session-id: test-session\r\n"));
            }
            assert_eq!(input["method"], method);
            if method == "tools/call" {
                match provider {
                    Provider::Hindsight => {
                        assert_eq!(input["params"]["name"], "list_memories");
                        assert_eq!(input["params"]["arguments"]["limit"], 1);
                    }
                    Provider::Context7 => {
                        assert_eq!(input["params"]["name"], "resolve-library-id");
                        assert_eq!(input["params"]["arguments"]["libraryName"], "react");
                    }
                    Provider::AnySearch => {
                        assert_eq!(input["params"]["name"], "search");
                        assert!(input["params"]["arguments"]["query"].is_string());
                    }
                }
            }
            if result.is_null() {
                write!(
                    stream,
                    "HTTP/1.1 202 Accepted\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                )
                .expect("notify");
            } else {
                let body = format!(
                    "data: {{\"jsonrpc\":\"2.0\",\"method\":\"progress\"}}\n\ndata: {}\r\n\r\n",
                    json!({"jsonrpc":"2.0","id":input["id"],"result":result})
                );
                write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nMcp-Session-Id: test-session\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}", body.len()).expect("response");
            }
        }
    });
    let mut reg = Registry::default();
    reg.install(super::super::manifest(provider.id()).expect("provider"))
        .expect("install");
    record(&mut reg, provider.id(), Check::Installed, Ok(())).expect("installed");
    let result = tauri::async_runtime::block_on(provider.probe_at(&mut reg, &url, || {
        assert!(
            provider == Provider::Context7,
            "anonymous check must not read credentials"
        );
        Some("test-only".into())
    }));
    server.join().expect("mock");
    (reg, result)
}

#[test]
fn anysearch_remains_anonymous_and_makes_the_search_call() {
    let (reg, result) = probe_for(
        Provider::AnySearch,
        json!([{"name":"search"}]),
        Some(json!({"content":[{"type":"text","text":"Results"}]})),
    );
    result.expect("search");
    assert_eq!(reg.get("anysearch").expect("entry").status, Status::Ready);
}

#[test]
fn context7_needs_both_tools_and_a_real_read_only_result() {
    let probe = |tools, live| probe_for(Provider::Context7, tools, live);
    let tools = json!([{"name":"resolve-library-id"},{"name":"query-docs"}]);
    let (reg, result) = probe(
        tools.clone(),
        Some(json!({"content":[{"type":"text","text":"React"}]})),
    );
    result.expect("success");
    assert_eq!(reg.get("context7").expect("entry").status, Status::Ready);

    let (reg, result) = probe(json!([{"name":"resolve-library-id"}]), None);
    assert!(result.expect_err("no docs").contains("query-docs"));
    assert!(matches!(
        reg.get("context7").expect("entry").status,
        Status::Failed {
            check: Check::ToolsAvailable,
            ..
        }
    ));

    for live in [
        json!({"content":[]}),
        json!({"isError":true,"content":[{"type":"text","text":"sensitive"}]}),
    ] {
        let (reg, result) = probe(tools.clone(), Some(live));
        assert!(!result.expect_err("failed probe").contains("sensitive"));
        assert!(matches!(
            reg.get("context7").expect("entry").status,
            Status::Failed {
                check: Check::LiveTest,
                ..
            }
        ));
    }
}

#[test]
fn missing_authorization_stops_before_network_and_records_failure() {
    let mut reg = Registry::default();
    reg.install(catalog::context7()).expect("install");
    let result = tauri::async_runtime::block_on(Provider::Context7.probe_at(
        &mut reg,
        "http://127.0.0.1:0",
        || None,
    ));
    assert!(result.expect_err("no auth").contains("重新安装"));
    assert!(matches!(
        reg.get("context7").expect("entry").status,
        Status::Failed {
            check: Check::RuntimeLoadable,
            ..
        }
    ));
}

#[test]
fn rejects_malformed_or_mismatched_replies_and_redacts_server_errors() {
    assert_eq!(
        parse_reply(br#"{"jsonrpc":"2.0","id":2,"result":{}}"#, 1),
        Ok(None)
    );
    for value in [
        json!({"jsonrpc":"2.0","id":1}),
        json!({"jsonrpc":"2.0","id":1,"error":{"message":"sensitive"}}),
    ] {
        assert!(
            !parse_reply(value.to_string().as_bytes(), 1)
                .expect_err("invalid reply")
                .contains("sensitive")
        );
    }
    assert_eq!(
        parse_reply(br#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#, 1),
        Ok(Some(json!({"ok":true})))
    );
}

#[test]
fn local_hindsight_probe_only_lists_memory_without_credentials_or_writes() {
    let (reg, result) = probe_for(
        Provider::Hindsight,
        json!([{"name":"retain"},{"name":"recall"},{"name":"reflect"},{"name":"list_memories"}]),
        Some(json!({"content":[{"type":"text","text":"[]"}]})),
    );
    result.unwrap();
    assert_eq!(reg.get("hindsight").unwrap().status, Status::Ready);
}
