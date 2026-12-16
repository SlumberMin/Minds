//! No production paths, browser, credential vault, model or external service.

use std::path::PathBuf;

use minds_capability::{ALL_CHECKS, compose_policy_layer, task_hints};
use minds_runtime_omp::mcp;
use serde_json::json;

use super::*;

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("minds-capability-{}.json", uuid::Uuid::new_v4())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn installed(m: Manifest) -> Registry {
    let mut reg = Registry::default();
    reg.install(m).expect("install");
    reg
}

fn ready(reg: &mut Registry, id: &str) {
    for check in ALL_CHECKS {
        record(reg, id, check, Ok(())).expect("record");
    }
}

#[test]
fn openui_never_reuses_an_old_fake_pass() {
    let old = json!({"entries":[{"manifest":catalog::openui(),"status":{"state":"ready"}}]});
    let reg: Registry = serde_json::from_value(old).expect("legacy registry");
    assert!(matches!(
        reg.get("openui").expect("entry").status,
        Status::Unsupported { .. }
    ));
    assert!(compose_policy_layer(&reg).is_empty());
    assert!(task_hints(&reg, "仪表盘").1.is_empty());
    assert!(
        manifest("openui")
            .expect_err("unsupported")
            .contains("不支持验证")
    );
    assert!(tauri::async_runtime::block_on(capability_verify("openui".into())).is_err());
}

#[test]
fn managed_mcp_switches_update_the_adapter_and_require_a_new_probe() {
    for provider in [Provider::AnySearch, Provider::Context7] {
        let temp = Temp::new();
        let path = &temp.0;
        let id = provider.id();
        let mut reg = installed(manifest(id).expect("builtin"));
        servers::install(&mut reg, id, path).expect("create");
        ready(&mut reg, id);
        assert_eq!(reg.ready().len(), 1);
        let mut reg = servers::toggle(reg, id, false, path, |_| Ok(())).expect("off");
        assert!(reg.ready().is_empty());
        assert!(!mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
        reg.install(manifest(id).expect("builtin"))
            .expect("reinstall");
        servers::install(&mut reg, id, path).expect("merge");
        assert_eq!(reg.get(id).expect("entry").status, Status::Disabled);
        assert!(!mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
        let reg = servers::toggle(reg, id, true, path, |_| Ok(())).expect("on");
        assert!(mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
        assert_eq!(reg.get(id).expect("entry").status, Status::Installed);
        assert!(reg.ready().is_empty());
    }
}

#[test]
fn failed_mcp_writes_never_save_success_and_failed_registry_writes_restore_the_switch() {
    let temp = Temp::new();
    let path = &temp.0;
    let mut reg = installed(catalog::context7());
    assert!(
        servers::toggle(reg.clone(), "context7", false, path, |_| panic!(
            "must not save"
        ))
        .is_err()
    );
    servers::install(&mut reg, "context7", path).expect("install");
    let err = servers::toggle(reg, "context7", false, path, |_| Err("read only".into()))
        .expect_err("save");
    assert_eq!(err, "read only");
    assert!(mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
}

#[test]
fn external_disable_or_removal_invalidates_hints_and_preserves_preferences() {
    let temp = Temp::new();
    let path = &temp.0;
    let mut reg = installed(catalog::context7());
    servers::install(&mut reg, "context7", path).expect("install");
    ready(&mut reg, "context7");
    let read = || mcp::snapshot_at(path).map_err(|e| e.to_string());
    let mut current = reg.clone();
    servers::reconcile(&mut current, read);
    assert!(!task_hints(&current, "React").1.is_empty());
    mcp::set_enabled_at(path, "context7", false).expect("disable externally");
    servers::reconcile(&mut current, read);
    assert_eq!(
        current.get("context7").expect("entry").status,
        Status::Disabled
    );
    assert!(task_hints(&current, "React").1.is_empty());
    servers::install(&mut reg, "context7", path).expect("reinstall");
    assert_eq!(reg.get("context7").expect("entry").status, Status::Disabled);
    reg.set_enabled("context7", true).expect("reset");
    ready(&mut reg, "context7");
    mcp::remove_at(path, "context7").expect("remove");
    servers::reconcile(&mut reg, read);
    assert!(reg.ready().is_empty());
}

#[test]
fn conflicting_config_is_not_replaced_and_credential_stays_a_reference() {
    let temp = Temp::new();
    let path = &temp.0;
    let original = json!({"mcpServers":{"context7":{"command":"example","future":1}}});
    std::fs::write(path, original.to_string()).expect("write");
    let mut reg = installed(catalog::context7());
    assert!(servers::install(&mut reg, "context7", path).is_err());
    assert_eq!(
        std::fs::read_to_string(path).expect("read"),
        original.to_string()
    );
    assert_eq!(
        Provider::Context7.config()["headers"]["Authorization"],
        "Bearer ${MINDS_PROVIDER_CONTEXT7_TOKEN}"
    );
}

#[test]
fn context_mode_install_writes_stdio_config_once() {
    let temp = Temp::new();
    let path = &temp.0;
    let mut reg = installed(catalog::context_mode());
    servers::install(&mut reg, "context-mode", path).expect("install");
    let snapshot = mcp::snapshot_at(path).expect("snapshot");
    let server = snapshot
        .servers
        .iter()
        .find(|server| server.name == "context-mode")
        .expect("context-mode server");
    assert_eq!(server.transport, "stdio");
    assert_eq!(server.target, super::context_mode::COMMAND);
    assert!(server.enabled);
    // A user's own same-named entry is never overwritten by a reinstall.
    let custom = json!({"mcpServers":{"context-mode":{"command":"mine","args":[],"future":1}}});
    std::fs::write(path, custom.to_string()).expect("write");
    assert!(servers::install(&mut reg, "context-mode", path).is_err());
    assert_eq!(
        std::fs::read_to_string(path).expect("read"),
        custom.to_string()
    );
}

#[test]
fn legacy_context7_can_be_disabled_but_cannot_be_certified_or_overwritten() {
    let temp = Temp::new();
    let path = &temp.0;
    let mut reg = installed(catalog::context7());
    let mut config = Provider::Context7.config();
    config.insert("url".into(), json!("https://mcp.context7.com/mcp"));
    mcp::upsert_at(path, "context7".into(), config).expect("old server");
    assert!(servers::preflight(&reg, "context7", path).is_err());
    ready(&mut reg, "context7");
    servers::reconcile(&mut reg, || {
        mcp::snapshot_at(path).map_err(|e| e.to_string())
    });
    assert!(reg.ready().is_empty());
    servers::toggle(reg, "context7", false, path, |_| Ok(())).expect("switch off");
    assert!(!mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
}

#[test]
fn registry_failure_leaves_no_orphan_and_adapter_failure_restores_prior_entry() {
    let temp = Temp::new();
    let path = &temp.0;
    let original = Registry::default();
    assert!(
        persist_install(original.clone(), catalog::context7(), Some(path), |_| Err(
            "read-only".into()
        ))
        .is_err()
    );
    assert!(!path.exists());
    std::fs::write(path, "{broken").expect("malformed config");
    let saved = std::cell::RefCell::new(Vec::new());
    assert!(
        persist_install(original.clone(), catalog::context7(), Some(path), |reg| {
            saved.borrow_mut().push(reg.clone());
            Ok(())
        })
        .is_err()
    );
    assert_eq!(
        *saved.borrow(),
        vec![installed(catalog::context7()), original]
    );
    assert_eq!(std::fs::read_to_string(path).expect("read"), "{broken");
}

#[test]
fn guided_mcp_installs_synchronize_the_named_service() {
    for id in ["context-mode", "hindsight"] {
        let temp = Temp::new();
        let path = &temp.0;
        let mut reg = installed(manifest(id).expect("catalog item"));
        let mut entry = if id == "context-mode" {
            super::context_mode::config()
        } else {
            Provider::Hindsight.config()
        };
        entry.insert("future".into(), json!(5));
        let config = json!({"mcpServers":{(id):entry}});
        std::fs::write(path, config.to_string()).expect("write");
        servers::install(&mut reg, id, path).expect("install");
        let reg = servers::toggle(reg, id, false, path, |_| Ok(())).expect("off");
        assert!(!mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
        servers::toggle(reg, id, true, path, |_| Ok(())).expect("on");
        let after: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).expect("read")).expect("json");
        assert_eq!(after["mcpServers"], config["mcpServers"]);
        assert!(mcp::snapshot_at(path).expect("snapshot").servers[0].enabled);
    }
}

#[test]
fn failed_or_incomplete_checks_persist_and_reject_instead_of_returning_a_list() {
    let mut reg = installed(catalog::context7());
    let id = "context7";
    for result in [Ok(()), Err("配置读取失败".into())] {
        let outcome = finish_verification(&mut reg, id, result, |saved| {
            assert!(matches!(
                saved.get(id).expect("entry").status,
                Status::Failed { .. }
            ));
            Ok(())
        });
        assert!(outcome.is_err());
        reg.set_enabled(id, true).expect("reset");
    }
    let error = record(&mut reg, id, Check::LiveTest, Err("限流".into()));
    let result = finish_verification(&mut reg, id, error, |saved| {
        assert!(matches!(
            saved.get(id).expect("entry").status,
            Status::Failed {
                check: Check::LiveTest,
                ..
            }
        ));
        Ok(())
    });
    assert_eq!(result.expect_err("failed"), "限流");
    ready(&mut reg, id);
    assert!(finish_verification(&mut reg, id, Ok(()), |_| Ok(())).is_ok());
}
