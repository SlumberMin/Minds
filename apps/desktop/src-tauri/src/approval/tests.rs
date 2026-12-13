use super::*;
use minds_runtime::approval::{PathRuleSet, PolicyMode, preset_rules};
use minds_runtime::domain::{
    ApprovalChoice, ApprovalIntent, Confidence, PathAccess, PathAccessKind, UiRequest,
};

fn approval(request_id: &str) -> RuntimeEvent {
    RuntimeEvent::UiRequested {
        request: UiRequest::Approval {
            request_id: request_id.into(),
            title: "Allow tool: write".into(),
            tool: "write".into(),
            call_id: None,
            choices: vec![ApprovalChoice {
                id: "Approve".into(),
                label: "Approve".into(),
                intent: ApprovalIntent::Approve,
            }],
            paths: vec![PathAccess {
                path: "c.txt".into(),
                access: PathAccessKind::Write,
            }],
            confidence: Confidence::Exact,
        },
    }
}

#[test]
fn an_approval_is_remembered_and_a_plain_event_is_not() {
    let pending = PendingApprovals::new();
    pending.record("s1", &approval("req-1"));
    pending.record("s1", &RuntimeEvent::SessionSettled);

    assert!(pending.get("s1", "req-1").is_some());
    assert!(pending.get("s1", "req-2").is_none());
    assert!(pending.get("s2", "req-1").is_none());
}

#[test]
fn forgetting_a_session_drops_its_approvals() {
    let pending = PendingApprovals::new();
    pending.record("s1", &approval("req-1"));
    pending.forget_session("s1");
    assert!(pending.get("s1", "req-1").is_none());
}

#[test]
fn the_oldest_approvals_are_dropped_once_a_session_runs_long() {
    let pending = PendingApprovals::new();
    for index in 0..(MAX_PER_SESSION + 5) {
        pending.record("s1", &approval(&format!("req-{index}")));
    }
    assert!(pending.get("s1", "req-0").is_none());
    assert!(pending.get("s1", "req-4").is_none());
    assert!(pending.get("s1", "req-5").is_some());
}

#[test]
fn a_repeated_request_id_replaces_the_earlier_record() {
    let pending = PendingApprovals::new();
    pending.record("s1", &approval("req-1"));
    pending.record("s1", &approval("req-1"));
    let sessions = pending.inner.lock().expect("lock");
    assert_eq!(sessions.get("s1").map(Vec::len), Some(1));
}

#[test]
fn a_policy_without_a_config_directory_still_applies_for_this_run() {
    let state = ApprovalPolicyState::load(None);
    assert_eq!(state.get().rules.rules.len(), preset_rules().len());

    let stored = ApprovalPolicy {
        mode: PolicyMode::ReadOnly,
        rules: PathRuleSet {
            preset_version: 0,
            customized: false,
            rules: Vec::new(),
        },
        hooks: Vec::new(),
    };
    state.replace(stored).expect("replace");
    let policy = state.get();
    assert_eq!(policy.mode, PolicyMode::ReadOnly);
    // What the caller wrote is what applies; taking newer presets is a
    // load-time decision, not a silent rewrite of someone's table.
    assert!(policy.rules.rules.is_empty());
}

#[test]
fn a_stored_policy_survives_a_reload() {
    let directory =
        std::env::temp_dir().join(format!("minds-approval-{}-reload", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);

    let state = ApprovalPolicyState::load(Some(directory.clone()));
    let mut policy = state.get();
    policy.mode = PolicyMode::Yolo;
    state.replace(policy).expect("save");

    let reloaded = ApprovalPolicyState::load(Some(directory.clone()));
    assert_eq!(reloaded.get().mode, PolicyMode::Yolo);

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn every_refusal_reads_as_a_sentence() {
    for refusal in [
        Refusal::UnknownOption { value: "x".into() },
        Refusal::UnexpectedAnswer,
        Refusal::PathRule {
            path: "/p".into(),
            rule: Some("~/.aws/".into()),
        },
        Refusal::PathRule {
            path: "/p".into(),
            rule: None,
        },
        Refusal::Hook {
            hook_id: "guard".into(),
            reason: None,
        },
    ] {
        assert!(!refusal_message(&refusal).is_empty());
    }
}
