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

/// Classify a `select` frame, which may be an approval or an ordinary choice.
///
/// `pending` is the list of announced-but-not-started tool calls, in the order
/// the assistant announced them. The earliest call with a matching tool name is
/// associated; anything else downgrades to `Partial` so the UI shows the raw
/// prompt rather than pretending to know which call it belongs to.
pub fn classify_select(frame: &SelectFrame, pending: &[PendingToolCall]) -> ClassifiedUiRequest {
    classify_marked(frame, pending, false)
}

/// OMP 19.6 can mark a select as an approval independently of its title.
/// Older releases use only the title. Do not infer a tool from unrelated calls.
pub(crate) fn classify_marked(
    frame: &SelectFrame,
    pending: &[PendingToolCall],
    marked: bool,
) -> ClassifiedUiRequest {
    let first_line = frame.title.lines().next().unwrap_or_default().trim();
    let Some(tool) = first_line
        .strip_prefix(APPROVAL_PREFIX)
        .or_else(|| marked.then_some("unknown"))
    else {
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

#[cfg(test)]
mod tests;
