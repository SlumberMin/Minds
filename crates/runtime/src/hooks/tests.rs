use super::*;

fn spec(event: HookEvent, matcher: Option<&str>) -> HookSpec {
    HookSpec {
        id: "test".into(),
        event,
        matcher: matcher.map(str::to_owned),
        command: String::new(),
        timeout_s: 1,
        status_message: None,
    }
}

fn input(event: HookEvent, tool: Option<&str>) -> HookInput {
    HookInput {
        event,
        session_id: None,
        tool: tool.map(str::to_owned),
        call_id: None,
        paths: Vec::new(),
    }
}

#[test]
fn exit_two_blocks_pre_tool_use_but_not_post_tool_use() {
    let before = interpret(HookEvent::PreToolUse, "a".into(), None, 2, "", "no", false);
    assert_eq!(before.decision, HookDecision::Deny);
    assert_eq!(before.reason.as_deref(), Some("no"));
    let after = interpret(
        HookEvent::PostToolUse,
        "a".into(),
        None,
        2,
        "",
        "note",
        false,
    );
    assert_eq!(after.decision, HookDecision::Passthrough);
    assert_eq!(after.system_message.as_deref(), Some("note"));
}

#[test]
fn json_can_deny_on_a_clean_exit() {
    let verdict = interpret(
        HookEvent::PermissionRequest,
        "a".into(),
        None,
        0,
        r#"{"decision":"deny","reason":"private key"}"#,
        "",
        false,
    );
    assert_eq!(verdict.decision, HookDecision::Deny);
    assert_eq!(verdict.reason.as_deref(), Some("private key"));
}

#[test]
fn hook_specific_permission_decision_is_honoured() {
    let verdict = interpret(
        HookEvent::PermissionRequest,
        "a".into(),
        None,
        0,
        r#"{"hookSpecificOutput":{"permissionDecision":"deny"}}"#,
        "",
        false,
    );
    assert_eq!(verdict.decision, HookDecision::Deny);
}

#[test]
fn other_nonzero_codes_only_show_feedback() {
    let verdict = interpret(HookEvent::Stop, "a".into(), None, 7, "", "heads up", false);
    assert_eq!(verdict.decision, HookDecision::Passthrough);
    assert_eq!(verdict.system_message.as_deref(), Some("heads up"));
}

#[test]
fn timeout_fails_closed_for_gating_events_only() {
    // A PermissionRequest hook that never answers must not become an
    // approval: gating events deny on timeout.
    let verdict = interpret(
        HookEvent::PermissionRequest,
        "a".into(),
        None,
        0,
        "",
        "",
        true,
    );
    assert_eq!(verdict.decision, HookDecision::Deny);
    assert!(verdict.timed_out);
    assert!(verdict.reason.is_some());

    // Non-gating events stay passthrough: PostToolUse already ran.
    let after = interpret(HookEvent::PostToolUse, "a".into(), None, 0, "", "", true);
    assert_eq!(after.decision, HookDecision::Passthrough);
    assert!(after.timed_out);
}

#[test]
fn matcher_splits_on_pipe_and_is_case_sensitive() {
    assert!(
        spec(HookEvent::PreToolUse, Some("Bash|Write"))
            .matches(&input(HookEvent::PreToolUse, Some("Write")))
    );
    assert!(
        !spec(HookEvent::PreToolUse, Some("Bash|Write"))
            .matches(&input(HookEvent::PreToolUse, Some("write")))
    );
    assert!(
        spec(HookEvent::PreToolUse, Some("*"))
            .matches(&input(HookEvent::PreToolUse, Some("anything")))
    );
}

#[test]
fn non_tool_events_ignore_their_matcher() {
    assert!(
        spec(HookEvent::SessionStart, Some("Bash")).matches(&input(HookEvent::SessionStart, None))
    );
}

#[test]
fn a_deny_short_circuits_the_chain() {
    let mut first = spec(HookEvent::PermissionRequest, None);
    first.id = "first".into();
    first.command = if cfg!(windows) {
        "echo no 1>&2 & exit /B 2".into()
    } else {
        "echo no 1>&2; exit 2".into()
    };
    let mut second = spec(HookEvent::PermissionRequest, None);
    second.id = "second".into();
    let report = run_hooks(&[first, second], &input(HookEvent::PermissionRequest, None));
    assert!(report.blocked);
    assert_eq!(report.verdicts.len(), 1, "the second hook must not run");
}

#[test]
fn a_missing_executable_is_reported_without_blocking() {
    let mut hook = spec(HookEvent::Stop, None);
    hook.command = "minds-no-such-hook-binary".into();
    let report = run_hooks(&[hook], &input(HookEvent::Stop, None));
    assert!(!report.blocked);
    assert!(report.verdicts[0].system_message.is_some());
}
