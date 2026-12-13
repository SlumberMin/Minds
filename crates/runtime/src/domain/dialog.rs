//! Questions, approvals and user answers.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Exact,
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathAccess {
    pub path: String,
    pub access: PathAccessKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathAccessKind {
    Read,
    Write,
}

/// What granting this choice would do.
///
/// The runtime sends only option labels, so the adapter classifies them once
/// and the UI disables by meaning rather than by position: a deny moved to the
/// front must stay live, and a second approve must not remain clickable after
/// the user's own rules blocked the write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalIntent {
    /// The label did not match a known approve/deny wording.
    #[default]
    Unknown,
    Approve,
    Deny,
}

impl ApprovalIntent {
    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalChoice {
    /// Opaque id the runtime expects back.
    pub id: String,
    pub label: String,
    /// Authorization meaning of the option, classified by the adapter.
    /// `Unknown` is omitted so payloads that predate intent round-trip byte for
    /// byte; readers default a missing value back to `Unknown`.
    #[serde(default, skip_serializing_if = "ApprovalIntent::is_unknown")]
    pub intent: ApprovalIntent,
}

/// One structured question from an `ask` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskQuestion {
    /// Question id the answer must echo back.
    pub id: String,
    pub question: String,
    /// Exact option labels; may be empty for a free-text question.
    pub options: Vec<String>,
    /// Whether more than one option may be selected.
    pub multi: bool,
    /// Index into `options` of the runtime's recommendation, when it has one.
    pub recommended: Option<i64>,
    /// Short heading the runtime suggests for this question.
    pub header: Option<String>,
}

/// One `ask` answer: exact option labels plus optional free text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskAnswer {
    pub id: String,
    pub selected_options: Vec<String>,
    pub custom_input: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum UiRequest {
    Approval {
        request_id: UiRequestId,
        title: String,
        tool: String,
        call_id: Option<ToolCallId>,
        choices: Vec<ApprovalChoice>,
        paths: Vec<PathAccess>,
        confidence: Confidence,
    },
    Select {
        request_id: UiRequestId,
        title: String,
        choices: Vec<String>,
        timeout_ms: Option<i64>,
    },
    Confirm {
        request_id: UiRequestId,
        title: String,
        message: Option<String>,
        /// The runtime's own deadline; the host should show it and answer in time.
        timeout_ms: Option<i64>,
    },
    Input {
        request_id: UiRequestId,
        title: String,
        placeholder: Option<String>,
        default_value: Option<String>,
        /// Mask the typed value: the runtime asked for a secret.
        secret: bool,
        timeout_ms: Option<i64>,
    },
    Editor {
        request_id: UiRequestId,
        title: String,
        initial_text: Option<String>,
        timeout_ms: Option<i64>,
    },
    /// One question per entry; `options` are exact labels the runtime accepts.
    Ask {
        request_id: UiRequestId,
        title: String,
        questions: Vec<AskQuestion>,
        timeout_ms: Option<i64>,
    },
    /// A complete HTML form; a host without a renderer must cancel (ADR-0008).
    Form {
        request_id: UiRequestId,
        title: String,
        html: String,
        timeout_ms: Option<i64>,
    },
    /// Send the user to a URL to finish something (an OAuth consent, a device
    /// login) and report back when they are done.
    ///
    /// A request rather than a notice: the runtime blocks until it is answered,
    /// so a host that only shows the URL leaves the flow waiting forever.
    OpenUrl {
        request_id: UiRequestId,
        url: String,
        /// The shorter loopback address, when the runtime offers one.
        launch_url: Option<String>,
        instructions: Option<String>,
    },
}

impl UiRequest {
    pub fn request_id(&self) -> &UiRequestId {
        match self {
            Self::Approval { request_id, .. }
            | Self::Select { request_id, .. }
            | Self::Confirm { request_id, .. }
            | Self::Input { request_id, .. }
            | Self::Editor { request_id, .. }
            | Self::Ask { request_id, .. }
            | Self::Form { request_id, .. }
            | Self::OpenUrl { request_id, .. } => request_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum UiAnswer {
    Choice {
        request_id: UiRequestId,
        value: String,
    },
    Confirm {
        request_id: UiRequestId,
        value: bool,
    },
    Text {
        request_id: UiRequestId,
        value: String,
    },
    /// One answer per question, in request order.
    Ask {
        request_id: UiRequestId,
        answers: Vec<AskAnswer>,
    },
    /// Form data keyed by control name, shaped as an HTML form submits it.
    Form {
        request_id: UiRequestId,
        data: serde_json::Map<String, Value>,
    },
    Cancel {
        request_id: UiRequestId,
    },
    /// The user finished what the URL asked for.
    OpenUrl {
        request_id: UiRequestId,
    },
}

impl UiAnswer {
    pub fn request_id(&self) -> &UiRequestId {
        match self {
            Self::Choice { request_id, .. }
            | Self::Confirm { request_id, .. }
            | Self::Text { request_id, .. }
            | Self::Ask { request_id, .. }
            | Self::Form { request_id, .. }
            | Self::OpenUrl { request_id }
            | Self::Cancel { request_id } => request_id,
        }
    }
}
