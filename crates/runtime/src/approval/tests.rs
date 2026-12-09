//! Ported from `apps/desktop/src/features/settings/model/path-rules.test.ts`
//! plus the review cases ADR-0012 adds. The renderer no longer evaluates rules,
//! so these are the only place the semantics are pinned.

use super::*;
use crate::domain::{ApprovalChoice, Confidence, PathAccess, PathAccessKind};

fn posix() -> MatchOptions {
    MatchOptions::for_home("/home/u")
}

fn windows() -> MatchOptions {
    MatchOptions::for_home("C:\\Users\\U")
}

fn custom(path: &str, is_directory: bool, read: PathDecision, write: PathDecision) -> PathRule {
    PathRule {
        id: "file-custom-1".into(),
        source: RuleSource::Custom,
        path: path.into(),
        is_directory,
        read,
        write,
        delete: PathDecision::Deny,
    }
}

fn set_with(rule: PathRule) -> PathRuleSet {
    PathRuleSet {
        preset_version: PRESET_VERSION,
        customized: false,
        rules: std::iter::once(rule).chain(preset_rules()).collect(),
    }
}

fn policy_with(rules: PathRuleSet) -> ApprovalPolicy {
    ApprovalPolicy {
        mode: PolicyMode::AskBeforeWrite,
        rules,
        hooks: Vec::new(),
    }
}

#[test]
fn normalizes_home_separators_and_trailing_slashes() {
    assert_eq!(normalize_path("~/.ssh/", &posix()), "/home/u/.ssh");
    assert_eq!(
        normalize_path("~\\.ssh\\config", &windows()),
        "c:/users/u/.ssh/config"
    );
    assert_eq!(normalize_path("C:/", &windows()), "c:/");
}

#[test]
fn splits_read_write_and_delete_for_the_same_file() {
    let set = default_rule_set();
    let read = evaluate(&set, "/home/u/.ssh/config", PathAction::Read, &posix());
    let write = evaluate(&set, "/home/u/.ssh/config", PathAction::Write, &posix());
    assert_eq!(read.decision, PathDecision::Allow);
    assert_eq!(write.decision, PathDecision::Ask);
}

#[test]
fn first_match_wins_so_a_file_rule_beats_the_directory_rule() {
    let set = default_rule_set();
    let public = evaluate(
        &set,
        "/home/u/.ssh/id_ed25519.pub",
        PathAction::Read,
        &posix(),
    );
    assert_eq!(public.decision, PathDecision::Allow);

    let private = evaluate(&set, "/home/u/.ssh/id_ed25519", PathAction::Read, &posix());
    assert_eq!(private.decision, PathDecision::Ask);
    assert_eq!(private.rule.as_deref(), Some("~/.ssh/"));
}

#[test]
fn a_directory_rule_covers_descendants_but_not_siblings() {
    let set = default_rule_set();
    let inside = evaluate(&set, "/home/u/.ssh/keys/a", PathAction::Delete, &posix());
    assert_eq!(inside.decision, PathDecision::Deny);

    let sibling = evaluate(&set, "/home/u/.sshx/a", PathAction::Delete, &posix());
    assert_eq!(sibling.rule, None);
}

#[test]
fn windows_paths_compare_case_insensitively() {
    let set = default_rule_set();
    let verdict = evaluate(
        &set,
        "c:\\users\\u\\.SSH\\Config",
        PathAction::Read,
        &windows(),
    );
    assert_eq!(verdict.rule.as_deref(), Some("~/.ssh/config"));
}

#[test]
fn a_star_matches_inside_one_segment_only() {
    let set = default_rule_set();
    let direct = evaluate(&set, "/home/u/.ssh/id_rsa.pub", PathAction::Read, &posix());
    assert_eq!(direct.rule.as_deref(), Some("~/.ssh/*.pub"));

    let nested = evaluate(
        &set,
        "/home/u/.ssh/keys/id_rsa.pub",
        PathAction::Read,
        &posix(),
    );
    assert_eq!(nested.rule.as_deref(), Some("~/.ssh/"));
}

#[test]
fn nothing_matching_falls_back_to_read_allow_and_write_ask() {
    let set = default_rule_set();
    let path = "/home/u/project/a.ts";
    assert_eq!(
        evaluate(&set, path, PathAction::Read, &posix()),
        Evaluation {
            decision: PathDecision::Allow,
            rule: None,
        }
    );
    assert_eq!(
        evaluate(&set, path, PathAction::Write, &posix()).decision,
        PathDecision::Ask
    );
    assert_eq!(
        evaluate(&set, path, PathAction::Delete, &posix()).decision,
        PathDecision::Ask
    );
}

#[test]
fn custom_rules_go_first_and_override_presets() {
    let set = set_with(custom(
        "~/.ssh/",
        true,
        PathDecision::Allow,
        PathDecision::Allow,
    ));
    assert_eq!(set.rules[0].source, RuleSource::Custom);
    let verdict = evaluate(&set, "/home/u/.ssh/id_rsa", PathAction::Delete, &posix());
    assert_eq!(verdict.decision, PathDecision::Deny);
}

#[test]
fn resetting_presets_keeps_the_users_own_rules_in_front() {
    let mut set = set_with(custom("~/x", false, PathDecision::Ask, PathDecision::Ask));
    set.rules.retain(|rule| rule.id != "file-preset-ssh");
    let reset = reset_presets(&set);
    assert!(!reset.customized);
    assert_eq!(reset.rules.len(), preset_rules().len() + 1);
    assert_eq!(reset.rules[0].id, "file-custom-1");
}

#[test]
fn an_untouched_table_takes_newer_presets_and_a_customized_one_does_not() {
    let stale = PathRuleSet {
        preset_version: 0,
        customized: false,
        rules: vec![custom("~/x", false, PathDecision::Ask, PathDecision::Ask)],
    };
    let upgraded = upgrade_presets(stale.clone());
    assert_eq!(upgraded.preset_version, PRESET_VERSION);
    assert_eq!(upgraded.rules.len(), preset_rules().len() + 1);

    let owned = PathRuleSet {
        customized: true,
        ..stale
    };
    let kept = upgrade_presets(owned.clone());
    assert_eq!(kept.rules, owned.rules);
    assert_eq!(kept.preset_version, PRESET_VERSION);
}

#[test]
fn the_mode_never_loosens_a_deny() {
    use PathAction::{Delete, Read, Write};
    assert_eq!(
        effective_decision(PolicyMode::Yolo, Delete, PathDecision::Deny),
        PathDecision::Deny
    );
    assert_eq!(
        effective_decision(PolicyMode::Yolo, Write, PathDecision::Ask),
        PathDecision::Allow
    );
    assert_eq!(
        effective_decision(PolicyMode::ReadOnly, Write, PathDecision::Allow),
        PathDecision::Deny
    );
    assert_eq!(
        effective_decision(PolicyMode::ReadOnly, Read, PathDecision::Ask),
        PathDecision::Ask
    );
    assert_eq!(
        effective_decision(PolicyMode::AskBeforeWrite, Write, PathDecision::Allow),
        PathDecision::Allow
    );
}

fn choice(id: &str, intent: ApprovalIntent) -> ApprovalChoice {
    ApprovalChoice {
        id: id.into(),
        label: id.into(),
        intent,
    }
}

/// The real three-option write approval: two approves and one deny.
fn pending(paths: Vec<PathAccess>) -> PendingApproval {
    PendingApproval {
        request_id: "req-1".into(),
        tool: "write".into(),
        call_id: Some("call-1".into()),
        choices: vec![
            choice("Approve", ApprovalIntent::Approve),
            choice("Approve write for this session", ApprovalIntent::Approve),
            choice("Deny", ApprovalIntent::Deny),
        ],
        paths,
    }
}

fn write_to(path: &str) -> PathAccess {
    PathAccess {
        path: path.into(),
        access: PathAccessKind::Write,
    }
}

fn answer(value: &str) -> UiAnswer {
    UiAnswer::Choice {
        request_id: "req-1".into(),
        value: value.into(),
    }
}

fn denying_hook() -> HookSpec {
    HookSpec {
        id: "guard".into(),
        event: HookEvent::PermissionRequest,
        matcher: None,
        command: if cfg!(windows) {
            "exit /B 2".into()
        } else {
            "exit 2".into()
        },
        timeout_s: 5,
        status_message: None,
    }
}

#[test]
fn a_recorded_request_becomes_a_pending_approval() {
    let request = UiRequest::Approval {
        request_id: "req-1".into(),
        title: "Allow tool: write".into(),
        tool: "write".into(),
        call_id: None,
        choices: vec![choice("Approve", ApprovalIntent::Approve)],
        paths: vec![write_to("c.txt")],
        confidence: Confidence::Exact,
    };
    let recorded = PendingApproval::from_request(&request).expect("an approval");
    assert_eq!(recorded.tool, "write");
    assert_eq!(recorded.paths.len(), 1);

    let other = UiRequest::Select {
        request_id: "req-2".into(),
        title: "Pick a model".into(),
        choices: vec!["a".into()],
        timeout_ms: None,
    };
    assert!(PendingApproval::from_request(&other).is_none());
}

#[test]
fn a_normal_approve_is_forwarded_when_nothing_forbids_it() {
    let policy = policy_with(default_rule_set());
    let review = review_answer(
        &policy,
        &pending(vec![write_to("/home/u/project/a.ts")]),
        &answer("Approve"),
        &posix(),
        Some("s1"),
    );
    assert!(review.forwarded());
    assert_eq!(review.intent, ApprovalIntent::Approve);
    // Hooks still ran: an empty spec list yields an empty, unblocking report.
    assert!(review.hooks.is_some());
}

#[test]
fn a_denial_is_forwarded_without_running_any_hook() {
    let mut policy = policy_with(default_rule_set());
    policy.hooks = vec![denying_hook()];
    let review = review_answer(
        &policy,
        &pending(vec![write_to("/home/u/.aws/credentials")]),
        &answer("Deny"),
        &posix(),
        None,
    );
    assert!(review.forwarded());
    assert_eq!(review.intent, ApprovalIntent::Deny);
    assert!(review.hooks.is_none(), "a refusal needs no script");
}

#[test]
fn a_cancelled_approval_is_a_refusal_and_is_forwarded() {
    let policy = policy_with(default_rule_set());
    let review = review_answer(
        &policy,
        &pending(vec![write_to("/home/u/.aws/credentials")]),
        &UiAnswer::Cancel {
            request_id: "req-1".into(),
        },
        &posix(),
        None,
    );
    assert!(review.forwarded());
    assert_eq!(review.intent, ApprovalIntent::Deny);
}

#[test]
fn a_path_rule_deny_refuses_every_approve_and_names_the_rule() {
    let policy = policy_with(set_with(custom(
        "~/.aws/",
        true,
        PathDecision::Allow,
        PathDecision::Deny,
    )));
    let review = review_answer(
        &policy,
        &pending(vec![write_to("/home/u/.aws/credentials")]),
        &answer("Approve write for this session"),
        &posix(),
        None,
    );
    assert_eq!(
        review.refusal,
        Some(Refusal::PathRule {
            path: "/home/u/.aws/credentials".into(),
            rule: Some("~/.aws/".into()),
        })
    );
    assert!(review.hooks.is_none(), "no script runs once a rule refused");
}

#[test]
fn an_unknown_label_is_treated_like_an_approve_not_like_a_deny() {
    let policy = policy_with(set_with(custom(
        "~/.aws/",
        true,
        PathDecision::Allow,
        PathDecision::Deny,
    )));
    let mut request = pending(vec![write_to("/home/u/.aws/credentials")]);
    request
        .choices
        .push(choice("Proceed anyway", ApprovalIntent::Unknown));
    let review = review_answer(&policy, &request, &answer("Proceed anyway"), &posix(), None);
    assert!(matches!(review.refusal, Some(Refusal::PathRule { .. })));
}

#[test]
fn read_only_mode_refuses_a_write_the_table_would_allow() {
    let policy = ApprovalPolicy {
        mode: PolicyMode::ReadOnly,
        rules: default_rule_set(),
        hooks: Vec::new(),
    };
    let review = review_answer(
        &policy,
        &pending(vec![write_to("/home/u/project/a.ts")]),
        &answer("Approve"),
        &posix(),
        None,
    );
    assert!(matches!(
        review.refusal,
        Some(Refusal::PathRule { rule: None, .. })
    ));
}

#[test]
fn a_hook_deny_refuses_an_approve_the_table_allows() {
    let mut policy = policy_with(default_rule_set());
    policy.hooks = vec![denying_hook()];
    let review = review_answer(
        &policy,
        &pending(vec![write_to("/home/u/project/a.ts")]),
        &answer("Approve"),
        &posix(),
        Some("s1"),
    );
    assert!(matches!(
        review.refusal,
        Some(Refusal::Hook { ref hook_id, .. }) if hook_id == "guard"
    ));
}

#[test]
fn an_answer_naming_something_the_request_never_offered_is_refused() {
    let policy = policy_with(default_rule_set());
    let review = review_answer(
        &policy,
        &pending(vec![]),
        &answer("Approve everything forever"),
        &posix(),
        None,
    );
    assert_eq!(
        review.refusal,
        Some(Refusal::UnknownOption {
            value: "Approve everything forever".into(),
        })
    );
}

#[test]
fn an_answer_to_another_request_is_refused() {
    let policy = policy_with(default_rule_set());
    let review = review_answer(
        &policy,
        &pending(vec![]),
        &UiAnswer::Choice {
            request_id: "req-9".into(),
            value: "Approve".into(),
        },
        &posix(),
        None,
    );
    assert_eq!(review.refusal, Some(Refusal::UnexpectedAnswer));
}

#[test]
fn the_preview_blocks_every_approve_and_leaves_denial_live() {
    let policy = policy_with(set_with(custom(
        "~/.aws/",
        true,
        PathDecision::Allow,
        PathDecision::Deny,
    )));
    let preview = preview(
        &policy,
        &pending(vec![write_to("/home/u/.aws/credentials")]),
        &posix(),
    );
    assert_eq!(
        preview.blocked_choices,
        vec![
            "Approve".to_string(),
            "Approve write for this session".to_string()
        ]
    );
    assert_eq!(preview.paths[0].decision, PathDecision::Deny);
}

#[test]
fn the_preview_blocks_nothing_when_the_table_is_silent() {
    let policy = policy_with(default_rule_set());
    let preview = preview(
        &policy,
        &pending(vec![write_to("/home/u/project/a.ts")]),
        &posix(),
    );
    assert!(preview.blocked_choices.is_empty());
    assert_eq!(preview.paths[0].decision, PathDecision::Ask);
}
