use super::*;
use crate::commands::tools::tests::TempDir;
use crate::tool_approval::HostToolApprover;
use minds_runtime::domain::{RuntimeEvent, UiAnswer, UiRequest};
use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};
use minds_tool_system::{
    AuditLog, NativeExecutor, PolicyMode, ToolPermissionManager, ToolRegistry, ToolResult,
    recipe::recipe_to_manifest,
};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const YAML: &str = r#"id: actual-id
name: example
version: '1'
description: test
steps:
  - id: only
    tool: recipe_actual-id
"#;

fn gateway() -> ToolGateway {
    let mut registry = ToolRegistry::new();
    registry.register(recipe_to_manifest(&Recipe::from_yaml(YAML).unwrap()));
    let mut native = NativeExecutor::new();
    native.register("recipe_actual-id", |_, ctx| {
        assert_eq!(ctx.session_id, "B");
        assert_eq!(ctx.workspace.as_deref(), Some(Path::new("/projects/demo")));
        Ok(ToolResult::text("done", 1))
    });
    ToolGateway::new(
        registry,
        Arc::new(native),
        ToolPermissionManager::new(PolicyMode::default()),
    )
}

#[test]
fn only_unique_listed_ids_are_runnable() {
    let dir = TempDir::new();
    let gateway = gateway();
    let sessions = SessionManager::new();
    let path = dir.0.join("different.yaml");
    std::fs::write(&path, YAML).unwrap();
    assert_eq!(refresh(&dir.0, &gateway).unwrap()[0].id, "actual-id");
    for id in [
        path.to_str().unwrap(),
        "different",
        "absent",
        "../different.yaml",
    ] {
        assert!(
            run(&gateway, &sessions, "A", id, HashMap::new())
                .unwrap_err()
                .contains("未列出")
        );
    }
    assert!(
        run(&gateway, &sessions, "missing", "actual-id", HashMap::new())
            .unwrap_err()
            .contains("会话")
    );
    std::fs::write(dir.0.join("duplicate.yml"), YAML).unwrap();
    assert!(refresh(&dir.0, &gateway).is_err());
    assert!(gateway.registry().lock().unwrap().recipes.is_empty());
}

#[test]
fn listed_snapshot_routes_to_the_initiating_session_without_holding_registry() {
    let dir = TempDir::new();
    let path = dir.0.join("different.yml");
    let db = dir.0.join("audit.db");
    std::fs::write(&path, YAML).unwrap();
    let gateway = Arc::new(gateway());
    gateway.set_audit_path(db.clone());
    let sessions = SessionManager::new();
    let approver = HostToolApprover::new(sessions.clone());
    gateway.set_approver(Arc::new(approver.clone()));
    let (cards, requests) = channel();
    for id in ["A", "B"] {
        let tx = cards.clone();
        sessions
            .open(
                id.to_owned(),
                Arc::new(|| {
                    let script: EventScript = serde_json::from_str(include_str!(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/../../../packages/runtime-contract/fixtures/demo-conversation.json"
                    )))
                    .unwrap();
                    Ok(Box::new(SyntheticAdapter::new(script, Clock::Instant)))
                }),
                Arc::new(move |batch| {
                    for event in batch.events {
                        if let RuntimeEvent::UiRequested {
                            request: UiRequest::Approval { request_id, .. },
                        } = event
                        {
                            tx.send((id, request_id)).unwrap();
                        }
                    }
                }),
                Default::default(),
            )
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while session_workspace(&sessions, id).is_err() {
            assert!(Instant::now() < deadline, "session did not bind");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let listed = refresh(&dir.0, &gateway).unwrap().remove(0);
    std::fs::remove_file(path).unwrap();
    let (tx, rx) = channel();
    let gw = Arc::clone(&gateway);
    let live = sessions.clone();
    std::thread::spawn(move || {
        tx.send(run(&gw, &live, "B", &listed.id, HashMap::new()))
            .unwrap();
    });
    let (id, request_id) = requests
        .recv_timeout(Duration::from_secs(3))
        .expect("approval must not deadlock");
    assert_eq!(id, "B");
    assert!(gateway.registry().try_lock().is_ok());
    assert!(refresh(&dir.0, &gateway).unwrap().is_empty());
    assert!(approver.resolve(&UiAnswer::Choice {
        request_id,
        value: "approve".into()
    }));
    let result = rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
    assert_eq!(result.step_results.len(), 1);
    let entries = AuditLog::open(&db)
        .unwrap()
        .query(&Default::default())
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].session_id, "B");
    sessions.close("A").unwrap();
    sessions.close("B").unwrap();
}
