//! Approval classification: the one module that knows what an approval *looks*
//! like on the wire.
//!
//! OMP has no dedicated approval frame. A tool permission prompt arrives as an
//! ordinary `select` UI request whose title starts with `Allow tool: <name>`
//! (verified against `packages/coding-agent/src/tools/approval.ts`, not inferred
//! from terminal output). That is a text contract, so the rest of Minds must not
//! depend on it directly — this module converts the frame into a structured
//! [`ClassifiedUiRequest`] and records how confident it is (risk R2).
//!
//! The classifier is a pure function of (request, pending tool calls). No global
//! state, no I/O, so every branch is exhaustively testable.

use std::collections::BTreeMap;

use serde_json::Value;

use minds_runtime::domain::{
    ApprovalChoice, ApprovalIntent, Confidence, PathAccess, PathAccessKind, ToolCallId, UiRequest,
    UiRequestId,
};

/// Classify an approval option by what granting it would allow.
///
/// The wire carries labels only, so this is a text contract — the same kind the
/// `Allow tool: ` prefix already relies on. Deliberately conservative: only a
/// label that clearly says deny is treated as a refusal. Everything else stays
/// `Unknown`, which the UI treats like an approve (disabled when the user's own
/// rules block the write). It is always safe to refuse; the reverse is not.
pub fn classify_intent(label: &str) -> ApprovalIntent {
    let word = label
        .trim()
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match word.as_str() {
        "deny" | "reject" | "refuse" | "decline" | "no" | "cancel" => ApprovalIntent::Deny,
        "approve" | "allow" | "accept" | "yes" | "always" | "permit" => ApprovalIntent::Approve,
        _ => ApprovalIntent::Unknown,
    }
}

/// The exact prefix OMP uses for a tool permission prompt.
pub const APPROVAL_PREFIX: &str = "Allow tool: ";

/// A tool call the assistant announced but has not started executing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingToolCall {
    pub call_id: ToolCallId,
    pub tool: String,
    /// Announcement order across both pending lists; approvals bind in this
    /// order so parallel same-name calls cannot cross-bind.
    pub seq: u64,
    /// Arguments as reported by the runtime, when it announced them.
    pub input: Option<Value>,
}

/// Outcome of classification: one of the runtime-agnostic UI requests, plus the
/// bookkeeping the UI needs to be honest about degradation.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassifiedUiRequest {
    pub request: UiRequest,
    /// Present only when the request was recognised as an approval.
    pub approval: Option<ApprovalEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalEvidence {
    /// The tool name parsed from the title.
    pub tool: String,
    /// Matched call, when one of the pending calls has the same tool name.
    pub call_id: Option<ToolCallId>,
    /// Whether both the prefix and the call association matched.
    pub confidence: Confidence,
    /// Read / write paths extracted from the matched call's arguments.
    pub paths: Vec<PathAccess>,
    /// The header rows of the original prompt, verbatim, so a partial match can
    /// still show the runtime's exact wording.
    pub detail: String,
}

/// A `select` request as the adapter sees it, before classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectFrame {
    pub request_id: UiRequestId,
    pub title: String,
    pub options: Vec<String>,
    pub timeout_ms: Option<i64>,
}

/// Every non-approval UI request the adapter can forward unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum PlainUiRequest {
    Select(SelectFrame),
    Confirm {
        request_id: UiRequestId,
        title: String,
        message: String,
        timeout_ms: Option<i64>,
    },
    Input {
        request_id: UiRequestId,
        title: String,
        placeholder: Option<String>,
        secret: bool,
        timeout_ms: Option<i64>,
    },
    Editor {
        request_id: UiRequestId,
        title: String,
        initial_text: Option<String>,
    },
    Ask(minds_runtime::domain::UiRequest),
    Form(minds_runtime::domain::UiRequest),
}

/// Classify a `select` frame, which may be an approval or an ordinary choice.
///
/// `pending` is the list of announced-but-not-started tool calls, in the order
/// the assistant announced them. The earliest call with a matching tool name is
/// associated; anything else downgrades to `Partial` so the UI shows the raw
/// prompt rather than pretending to know which call it belongs to.
pub fn classify_select(frame: &SelectFrame, pending: &[PendingToolCall]) -> ClassifiedUiRequest {
    let first_line = frame.title.lines().next().unwrap_or_default().trim();
    let Some(tool) = first_line.strip_prefix(APPROVAL_PREFIX) else {
        return ClassifiedUiRequest {
            request: UiRequest::Select {
                request_id: frame.request_id.clone(),
                title: frame.title.clone(),
                choices: frame.options.clone(),
                timeout_ms: frame.timeout_ms,
            },
            approval: None,
        };
    };

    let tool = tool.trim().to_string();
    let matched = pending.iter().find(|call| call.tool == tool);

    let (call_id, paths, confidence) = match matched {
        Some(call) => (
            Some(call.call_id.clone()),
            extract_paths(&tool, call.input.as_ref()),
            Confidence::Exact,
        ),
        None => (None, Vec::new(), Confidence::Partial),
    };

    let choices = frame
        .options
        .iter()
        .map(|label| ApprovalChoice {
            // The wire answer is the option's exact label, not an index.
            id: label.clone(),
            label: label.clone(),
            intent: classify_intent(label),
        })
        .collect::<Vec<_>>();

    ClassifiedUiRequest {
        request: UiRequest::Approval {
            request_id: frame.request_id.clone(),
            title: frame.title.clone(),
            tool: tool.clone(),
            call_id: call_id.clone(),
            choices,
            paths: paths.clone(),
            confidence,
        },
        approval: Some(ApprovalEvidence {
            tool,
            call_id,
            confidence,
            paths,
            detail: frame.title.clone(),
        }),
    }
}

/// Argument keys that name a path a tool would modify.
const WRITE_PATH_KEYS: &[&str] = &["path", "file_path", "filePath", "target", "destination"];
/// Argument keys that name a directory a tool only reads from.
const READ_PATH_KEYS: &[&str] = &["cwd", "directory", "dir", "source", "root"];
/// Tools whose whole purpose is to write.
const WRITE_TOOLS: &[&str] = &["edit", "write", "apply_patch", "create", "notebookedit"];

/// Pull the paths an approval would touch out of a tool call's arguments.
///
/// This mirrors the structured-review idea from Codex's approval payload: show
/// the user which files are involved, not just a blob of JSON. Unknown argument
/// shapes yield no paths rather than a guess.
///
/// A `path`-style argument is reported as a write only for tools known to
/// write; for everything else the access is unknown, so it is reported as read
/// and the UI shows the tool name alongside it.
pub fn extract_paths(tool: &str, input: Option<&Value>) -> Vec<PathAccess> {
    let Some(Value::Object(map)) = input else {
        return Vec::new();
    };
    let writes = WRITE_TOOLS
        .iter()
        .any(|name| tool.eq_ignore_ascii_case(name));
    let path_access = if writes {
        PathAccessKind::Write
    } else {
        PathAccessKind::Read
    };

    let mut found: BTreeMap<String, PathAccessKind> = BTreeMap::new();
    for key in WRITE_PATH_KEYS {
        if let Some(Value::String(path)) = map.get(*key) {
            found.insert(path.clone(), path_access);
        }
    }
    for key in READ_PATH_KEYS {
        if let Some(Value::String(path)) = map.get(*key) {
            found.entry(path.clone()).or_insert(PathAccessKind::Read);
        }
    }

    found
        .into_iter()
        .map(|(path, access)| PathAccess { path, access })
        .collect()
}

/// Classify an `ask` wire request, preserving options and the recommendation.
pub fn classify_ask(
    request_id: UiRequestId,
    title: String,
    questions: Vec<minds_runtime::domain::AskQuestion>,
    timeout_ms: Option<i64>,
) -> UiRequest {
    UiRequest::Ask {
        request_id,
        title,
        questions,
        timeout_ms,
    }
}

/// A form request, forwarded verbatim: rendering is the host's problem.
pub fn classify_form(
    request_id: UiRequestId,
    title: String,
    html: String,
    timeout_ms: Option<i64>,
) -> UiRequest {
    UiRequest::Form {
        request_id,
        title,
        html,
        timeout_ms,
    }
}

#[cfg(test)]
mod tests {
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
    fn ask_preserves_options_and_the_recommendation() {
        let request = classify_ask(
            "req-ask".into(),
            "需要你回答".into(),
            vec![minds_runtime::domain::AskQuestion {
                id: "q1".into(),
                question: "Which platform?".into(),
                options: vec!["Windows".into(), "macOS".into()],
                multi: false,
                recommended: Some(0),
                header: None,
            }],
            None,
        );
        let UiRequest::Ask { questions, .. } = &request else {
            panic!("expected ask");
        };
        assert_eq!(questions[0].options, vec!["Windows", "macOS"]);
        assert_eq!(questions[0].recommended, Some(0));
        assert!(!questions[0].multi);
    }
}
