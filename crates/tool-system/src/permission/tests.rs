use super::*;
use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolCategory};
use serde_json::json;

fn make_tool(id: &str, annotations: ToolAnnotations) -> ToolManifest {
    ToolManifest {
        id: id.into(),
        name: id.into(),
        description: format!("{id} tool"),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({"type": "object"}),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: id.into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations,
        execution: ExecutionPolicy::default(),
    }
}

#[test]
fn read_only_tool_auto_approved() {
    let annotations = ToolAnnotations {
        read_only_hint: true,
        ..Default::default()
    };
    let tool = make_tool("git_status", annotations);

    let manager = ToolPermissionManager::new(PolicyMode::AskBeforeWrite);
    assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
}

#[test]
fn destructive_tool_requires_confirmation() {
    let annotations = ToolAnnotations {
        destructive_hint: true,
        ..Default::default()
    };
    let tool = make_tool("file_delete", annotations);

    let manager = ToolPermissionManager::new(PolicyMode::Yolo);
    assert!(matches!(
        manager.check(&tool, &json!({})),
        PermissionDecision::Ask { .. }
    ));
}

#[test]
fn admin_tool_always_denied() {
    let annotations = ToolAnnotations {
        requires_admin: true,
        ..Default::default()
    };
    let tool = make_tool("system_config", annotations);

    let manager = ToolPermissionManager::new(PolicyMode::Yolo);
    assert!(matches!(
        manager.check(&tool, &json!({})),
        PermissionDecision::Deny { .. }
    ));
}

#[test]
fn user_rule_overrides_default() {
    let tool = make_tool("custom_tool", ToolAnnotations::default());

    let mut manager = ToolPermissionManager::new(PolicyMode::AskBeforeWrite);
    manager.add_rule(ToolRule {
        pattern: "custom_tool".into(),
        decision: RuleDecision::Allow,
        reason: Some("user trusted this tool".into()),
    });

    assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
}

#[test]
fn session_override_takes_precedence() {
    let tool = make_tool("test_tool", ToolAnnotations::default());

    let mut manager = ToolPermissionManager::new(PolicyMode::ReadOnly);
    manager.set_session_overrides(SessionOverrides {
        allowed: vec!["test_tool".into()],
        denied: vec![],
    });

    assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
}

#[test]
fn a_path_argument_under_a_denied_prefix_is_denied() {
    let tool = make_tool(
        "file_read",
        ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
    );
    let mut manager = ToolPermissionManager::new(PolicyMode::Yolo);
    manager.add_path_rule(PathArgRule {
        prefix: "C:\\secret".into(),
        decision: RuleDecision::Deny,
    });
    assert!(matches!(
        manager.check(&tool, &json!({"path": "c:/Secret/a.txt"})),
        PermissionDecision::Deny { .. }
    ));
    assert_eq!(
        manager.check(&tool, &json!({"path": "c:/secretive/a.txt"})),
        PermissionDecision::Allow
    );
    assert!(matches!(
        manager.check(&tool, &json!({"paths": ["x", "C:/secret"]})),
        PermissionDecision::Deny { .. }
    ));
}

#[test]
fn a_session_allow_cannot_lift_a_path_deny() {
    let tool = make_tool("t", ToolAnnotations::default());
    let mut manager = ToolPermissionManager::new(PolicyMode::Yolo);
    manager.set_session_overrides(SessionOverrides {
        allowed: vec!["t".into()],
        denied: vec![],
    });
    manager.add_path_rule(PathArgRule {
        prefix: "/etc".into(),
        decision: RuleDecision::Deny,
    });
    assert!(matches!(
        manager.check(&tool, &json!({"path": "/etc/passwd"})),
        PermissionDecision::Deny { .. }
    ));
    assert_eq!(
        manager.check(&tool, &json!({"path": "/home"})),
        PermissionDecision::Allow
    );
}

#[test]
fn wildcard_pattern_matching() {
    assert!(matches_pattern("git_*", "git_status"));
    assert!(matches_pattern("git_*", "git_diff"));
    assert!(!matches_pattern("git_*", "file_read"));
    assert!(matches_pattern("*", "anything"));
    assert!(matches_pattern("test_*_tool", "test_my_tool"));
}

#[test]
fn read_only_mode_denies_write_tools() {
    let tool = make_tool("file_write", ToolAnnotations::default());

    let manager = ToolPermissionManager::new(PolicyMode::ReadOnly);
    assert!(matches!(
        manager.check(&tool, &json!({})),
        PermissionDecision::Deny { .. }
    ));
}

#[test]
fn yolo_mode_allows_everything_except_admin() {
    let tool = make_tool("file_write", ToolAnnotations::default());

    let manager = ToolPermissionManager::new(PolicyMode::Yolo);
    assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
}
