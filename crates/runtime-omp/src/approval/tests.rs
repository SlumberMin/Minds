use super::*;
use serde_json::json;

fn select(title: &str, options: &[&str]) -> SelectFrame {
    SelectFrame {
        request_id: "req-1".into(),
        title: title.into(),
        options: options.iter().map(|option| (*option).to_string()).collect(),
        timeout_ms: None,
    }
}

fn pending(tool: &str, call_id: &str, input: Value) -> PendingToolCall {
    PendingToolCall {
        seq: 0,
        call_id: call_id.into(),
        tool: tool.into(),
        input: Some(input),
    }
}

#[test]
fn recognises_an_approval_and_associates_the_pending_call() {
    let frame = select(
        "Allow tool: shell\nReason: runs a command",
        &["Allow once", "Always allow", "Deny"],
    );
    let calls = vec![pending(
        "shell",
        "call-1",
        json!({ "command": "ls", "cwd": "/repo" }),
    )];

    let classified = classify_select(&frame, &calls);
    let UiRequest::Approval {
        tool,
        call_id,
        confidence,
        choices,
        paths,
        ..
    } = &classified.request
    else {
        panic!("expected an approval, got {:?}", classified.request);
    };

    assert_eq!(tool, "shell");
    assert_eq!(call_id.as_deref(), Some("call-1"));
    assert_eq!(*confidence, Confidence::Exact);
    assert_eq!(choices.len(), 3);
    // The wire answer is the label, so `id` must equal `label`.
    assert_eq!(choices[0].id, "Allow once");
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0].path, "/repo");
}

/// The real write-approval frame has two approves and one deny. Position
/// carries no meaning — the user's rules must disable both approves and
/// leave every deny live, whatever order the runtime sends them in.
#[test]
fn classifies_the_real_three_option_approval_by_intent() {
    let frame = select(
        "Allow tool: write\nPath: c.txt",
        &["Approve", "Approve write for this session", "Deny"],
    );
    let classified = classify_select(&frame, &[]);
    let UiRequest::Approval { choices, .. } = &classified.request else {
        panic!("expected an approval");
    };
    let intents: Vec<ApprovalIntent> = choices.iter().map(|choice| choice.intent).collect();
    assert_eq!(
        intents,
        vec![
            ApprovalIntent::Approve,
            ApprovalIntent::Approve,
            ApprovalIntent::Deny
        ]
    );
}

#[test]
fn a_reordered_deny_is_still_recognised() {
    let reordered = select("Allow tool: shell", &["Deny", "Allow once"]);
    let classified = classify_select(&reordered, &[]);
    let UiRequest::Approval { choices, .. } = &classified.request else {
        panic!("expected an approval");
    };
    assert_eq!(choices[0].intent, ApprovalIntent::Deny);
    assert_eq!(choices[1].intent, ApprovalIntent::Approve);
}

#[test]
fn an_unknown_label_is_not_guessed_as_a_deny() {
    let frame = select("Allow tool: shell", &["Proceed anyway", "Deny"]);
    let classified = classify_select(&frame, &[]);
    let UiRequest::Approval { choices, .. } = &classified.request else {
        panic!("expected an approval");
    };
    assert_eq!(choices[0].intent, ApprovalIntent::Unknown);
    assert_eq!(choices[1].intent, ApprovalIntent::Deny);
}

#[test]
fn a_changed_prefix_degrades_to_a_plain_select_instead_of_crashing() {
    let frame = select("Permit tool: shell", &["Yes", "No"]);
    let classified = classify_select(&frame, &[]);
    assert!(classified.approval.is_none());
    assert!(matches!(classified.request, UiRequest::Select { .. }));
}

#[test]
fn a_known_tool_with_no_pending_call_is_partial() {
    let frame = select("Allow tool: shell", &["Allow", "Deny"]);
    let classified = classify_select(&frame, &[]);
    let Some(evidence) = &classified.approval else {
        panic!("should still be an approval");
    };
    assert_eq!(evidence.confidence, Confidence::Partial);
    assert!(evidence.call_id.is_none());
    // The original wording survives, so the UI can show it verbatim.
    assert_eq!(evidence.detail, "Allow tool: shell");
}

#[test]
fn associates_the_earliest_matching_call() {
    let frame = select("Allow tool: shell", &["Allow", "Deny"]);
    let calls = vec![
        pending("shell", "first", json!({})),
        pending("shell", "second", json!({})),
    ];
    let classified = classify_select(&frame, &calls);
    let UiRequest::Approval { call_id, .. } = &classified.request else {
        panic!("expected approval");
    };
    assert_eq!(call_id.as_deref(), Some("first"));
}

#[test]
fn ignores_a_pending_call_for_a_different_tool() {
    let frame = select("Allow tool: shell", &["Allow"]);
    let calls = vec![pending("edit", "call-9", json!({ "path": "/x" }))];
    let classified = classify_select(&frame, &calls);
    let Some(evidence) = &classified.approval else {
        panic!("expected approval");
    };
    assert_eq!(evidence.confidence, Confidence::Partial);
    assert!(evidence.paths.is_empty());
}

#[test]
fn trims_whitespace_around_the_tool_name() {
    let frame = select("  Allow tool:   shell  \nArguments: …", &["Allow"]);
    let classified = classify_select(&frame, &[]);
    let Some(evidence) = &classified.approval else {
        panic!("expected approval");
    };
    assert_eq!(evidence.tool, "shell");
}

#[test]
fn ordinary_choice_requests_are_not_approvals() {
    let frame = select("Pick a model", &["claude", "gpt"]);
    let classified = classify_select(&frame, &[]);
    assert!(classified.approval.is_none());
    let UiRequest::Select { choices, .. } = &classified.request else {
        panic!("expected select");
    };
    assert_eq!(choices, &["claude".to_string(), "gpt".to_string()]);
}

#[test]
fn extracts_write_paths_for_a_writing_tool() {
    let paths = extract_paths(
        "edit",
        Some(&json!({ "file_path": "/repo/src/lib.rs", "old": "a", "new": "b" })),
    );
    assert_eq!(
        paths,
        vec![PathAccess {
            path: "/repo/src/lib.rs".into(),
            access: PathAccessKind::Write,
        }]
    );
}

#[test]
fn extracts_read_paths_from_cwd() {
    let paths = extract_paths("shell", Some(&json!({ "command": "ls", "cwd": "/repo" })));
    assert_eq!(
        paths,
        vec![PathAccess {
            path: "/repo".into(),
            access: PathAccessKind::Read,
        }]
    );
}

#[test]
fn unknown_arguments_yield_no_paths_rather_than_a_guess() {
    assert!(extract_paths("shell", Some(&json!({ "command": "ls" }))).is_empty());
    assert!(extract_paths("shell", None).is_empty());
    assert!(extract_paths("shell", Some(&json!(["not", "an", "object"]))).is_empty());
}

#[test]
fn marked_approval_is_not_a_plain_question() {
    let frame = select("运行此操作？", &["Allow once", "Deny"]);
    assert!(classify_marked(&frame, &[], true).approval.is_some());
    assert!(classify_marked(&frame, &[], false).approval.is_none());
}
