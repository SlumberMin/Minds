use super::*;
use crate::hooks::HookSpec;

pub(super) fn posix() -> MatchOptions {
    MatchOptions::for_home("/home/u")
}

pub(super) fn windows() -> MatchOptions {
    MatchOptions::for_home("C:\\Users\\U")
}

pub(super) fn custom(
    path: &str,
    is_directory: bool,
    read: PathDecision,
    write: PathDecision,
) -> PathRule {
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

pub(super) fn set_with(rule: PathRule) -> PathRuleSet {
    PathRuleSet {
        preset_version: PRESET_VERSION,
        customized: false,
        rules: std::iter::once(rule).chain(preset_rules()).collect(),
    }
}

pub(super) fn policy_with(rules: PathRuleSet) -> ApprovalPolicy {
    ApprovalPolicy {
        mode: PolicyMode::AskBeforeWrite,
        rules,
        hooks: Vec::new(),
    }
}

pub(super) fn choice(id: &str, intent: ApprovalIntent) -> ApprovalChoice {
    ApprovalChoice {
        id: id.into(),
        label: id.into(),
        intent,
    }
}

/// The real three-option write approval: two approves and one deny.
pub(super) fn pending(paths: Vec<PathAccess>) -> PendingApproval {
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

pub(super) fn write_to(path: &str) -> PathAccess {
    PathAccess {
        path: path.into(),
        access: PathAccessKind::Write,
    }
}

pub(super) fn answer(value: &str) -> UiAnswer {
    UiAnswer::Choice {
        request_id: "req-1".into(),
        value: value.into(),
    }
}

pub(super) fn denying_hook() -> HookSpec {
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
