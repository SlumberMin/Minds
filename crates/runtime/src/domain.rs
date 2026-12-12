//! Minds domain model for agent runtimes.
//!
//! These types mirror `packages/runtime-contract/src/domain.ts` exactly on the
//! wire (serde renames are part of the contract). No adapter-specific wire
//! names may appear here: adapters normalise their protocol into these shapes
//! at their own boundary. See `docs/architecture/runtime-adapter.md` §3.1.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type SessionId = String;
pub type MessageId = String;
pub type ToolCallId = String;
pub type TurnId = String;
pub type UiRequestId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeKind {
    Omp,
    Custom,
    ThirdParty,
}

/// Where a runtime binary came from. `synthetic` is the in-repo test runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeSource {
    System,
    Managed,
    Bundled,
    Synthetic,
}

/// Capability bits are reported by the adapter, never inferred from versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub streaming: bool,
    pub tool_calls: bool,
    pub interrupt: bool,
    pub ui_requests: bool,
    pub approvals: bool,
    pub session_list: bool,
    pub subagents: bool,
    pub model_switch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDescriptor {
    pub id: String,
    pub kind: RuntimeKind,
    pub display_name: String,
    pub version: Option<String>,
    pub source: RuntimeSource,
    pub capabilities: Capabilities,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRef {
    pub session_id: SessionId,
    /// Working directory the session was opened for, when the runtime reports it.
    pub cwd: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageStatus {
    Streaming,
    Complete,
    Error,
}

/// Incremental patch applied to a single message. Ordering is guaranteed by
/// the event pump, which coalesces consecutive patches for the same message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub append_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub append_reasoning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<MessageStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolCallPhase {
    Started,
    Updated,
    /// The call is paused awaiting the user's approval (or other input)
    /// before it may proceed. Serialized kebab-case to match the contract.
    #[serde(rename = "requires-action")]
    RequiresAction,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallEvent {
    pub call_id: ToolCallId,
    pub phase: ToolCallPhase,
    /// Tool name as the runtime reports it. Displayed verbatim, never translated.
    pub tool: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRef {
    /// Data URL or absolute path; the adapter decides what the runtime accepts.
    pub source: String,
    pub mime_type: Option<String>,
}

/// Minds' own host command. Unrelated to any runtime's wire format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum HostCommand {
    Prompt {
        text: String,
        images: Vec<ImageRef>,
    },
    Steer {
        text: String,
    },
    Abort,
    AnswerUi {
        answer: UiAnswer,
    },
    SwitchModel {
        provider: String,
        model_id: String,
    },
    /// Change how hard the model thinks for the open session.
    ///
    /// A selector, not an effort: `auto` lets the runtime pick, `off` disables
    /// thinking, and the rest are efforts the active model accepts. Which ones
    /// are valid comes from `ModelChanged::thinking_levels`.
    SetThinkingLevel {
        level: ThinkingLevel,
    },
    /// Move the runtime onto another session.
    ///
    /// Needed because a pre-started process has no session of its own: it is
    /// launched session-less so it can serve whichever one the user opens, and
    /// this is what points it at that one.
    SwitchSession {
        session_id: String,
    },
    /// Move the conversation's leaf to an earlier entry, keeping the abandoned
    /// side in the file.
    NavigateTree {
        entry_id: String,
        summarize: bool,
    },
    /// Copy the conversation through `entry_id` into a new session file.
    Fork {
        entry_id: Option<String>,
    },
    /// Rename the session; the runtime stores the name in its file.
    Rename {
        name: String,
    },
    /// Start an OAuth login for a provider.
    ///
    /// The flow arrives as `open_url` and `input` requests, so it needs a live
    /// session: the host answers those, and the login completes when they are.
    Login {
        provider_id: String,
    },
}

/// A host question that needs the runtime's own answer.
///
/// Unlike [`HostCommand`], which is fire-and-forget, a query is a round trip:
/// the caller blocks until the runtime answers. Keep this set small — anything
/// derivable from the session file belongs to the offline readers, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeQuery {
    /// The runtime's authoritative totals for its attached session.
    SessionStats,
    /// Which of these sessions a running process owns, probed without taking
    /// ownership. Lets the host refuse to double-attach.
    SessionLease { session_ids: Vec<String> },
    /// OAuth-capable providers and their login state.
    LoginProviders,
}

/// Runtime-reported context-window pressure, when the runtime knows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsage {
    pub tokens: i64,
    pub context_window: i64,
    pub percent: f64,
}

/// The runtime's own account of a session: message counts, token totals, cost.
///
/// This is the authoritative source — the turn-by-turn accumulation in the
/// renderer can only see what the runtime happened to report mid-flight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStats {
    pub session_id: String,
    pub user_messages: i64,
    pub assistant_messages: i64,
    pub tool_calls: i64,
    pub tool_results: i64,
    pub total_messages: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub total_tokens: i64,
    pub reasoning_tokens: i64,
    pub premium_requests: f64,
    pub cost: f64,
    pub context: Option<ContextUsage>,
}

/// A provider that can sign in through the browser instead of an API key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginProvider {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub authenticated: bool,
}

/// The answer to a [`RuntimeQuery`].
#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeQueryResult {
    Stats(SessionStats),
    Lease {
        held: Vec<String>,
        unknown: Vec<String>,
    },
    LoginProviders(Vec<LoginProvider>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TurnStatus {
    Completed,
    Aborted,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StopReason {
    Shutdown,
    Crashed,
    Restarted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub level: NoticeLevel,
    pub message: String,
    /// Machine-readable tag for UI grouping; free-form and adapter-owned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubagentPhase {
    Started,
    Updated,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentEvent {
    pub subagent_id: String,
    pub phase: SubagentPhase,
    pub title: Option<String>,
    pub status: Option<String>,
}

/// Token usage and cost for one completed turn.
///
/// Cache counters stay separate from plain input: a cache miss is often the
/// dominant cost, and merging them would hide the attribution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageReport {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub total_tokens: i64,
    pub cost: UsageCost,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageCost {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub total: f64,
}

/// One slash command the runtime offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashCommand {
    pub name: String,
    pub description: Option<String>,
    /// Argument hint shown beside the name, e.g. `[model]`.
    pub argument_hint: Option<String>,
    pub aliases: Vec<String>,
    /// `builtin`, `skill`, `mcp`, … — where it comes from.
    pub source: String,
}

/// Where a runtime stands in its execution lifecycle.
///
/// Modelled after OpenHands' 11-state `AgentState` enum, adapted to the
/// adapters Minds actually ships. The enum is exhaustive: a missing state
/// would be a compile error, not a silent misclassification.
///
/// ```text
/// Idle → Starting → Running ↔ AwaitingInput
///                        ↘ AwaitingApproval
///                        ↘ Paused → Running (resume)
///                        ↘ Stopped
///                        ↘ Finished
///                        ↘ Failed
///                        ↘ RateLimited
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionState {
    /// No runtime process attached.
    Idle,
    /// Process launched, RPC handshake in flight.
    Starting,
    /// Agent loop is actively processing.
    Running,
    /// Agent yielded and is waiting for the user's next prompt.
    AwaitingInput,
    /// A tool call is pending human approval.
    AwaitingApproval,
    /// User or system paused the run; resumable.
    Paused,
    /// The runtime exited cleanly.
    Stopped,
    /// The agent declared its task complete.
    Finished,
    /// An unrecoverable error stopped the run.
    Failed,
    /// The provider is throttling; the adapter is backing off.
    RateLimited,
    /// The runtime process disappeared without a clean exit.
    Disconnected,
}

impl ExecutionState {
    /// Whether the agent is doing something right now — neither idle nor
    /// waiting for anything.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Running | Self::Starting)
    }

    /// Whether the agent is blocked on the user for input or approval.
    pub fn is_waiting_on_user(self) -> bool {
        matches!(self, Self::AwaitingInput | Self::AwaitingApproval)
    }

    /// Whether a paused run can be resumed from this state.
    pub fn is_resumable(self) -> bool {
        matches!(self, Self::Paused | Self::RateLimited)
    }

    /// Whether the run is over and cannot progress without a new start.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Stopped | Self::Finished | Self::Failed)
    }
}

/// How hard a model thinks. Runtime-independent: each adapter maps it onto its
/// own vocabulary.
///
/// `Auto` lets the runtime choose, `Off` turns thinking off, and the rest are
/// efforts ordered from cheapest to most expensive. A model accepts only some of
/// them; the adapter clamps anything else, so the UI should offer exactly what
/// `ModelChanged::thinking_levels` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThinkingLevel {
    Auto,
    Off,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

/// Normalised runtime event. This is the only event shape the UI ever sees.
///
/// Note: the fixture files in `packages/runtime-contract/fixtures/` are the
/// shared wire contract; a test in this crate parses them to keep the two sides
/// in lockstep.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeEvent {
    Bound {
        session: SessionRef,
    },
    /// The session's model changed.
    ///
    /// Sent when the user picks one and when a slash command does; the header
    /// needs it because the model is the single most useful piece of context
    /// about what a reply came from.
    ModelChanged {
        provider: String,
        model_id: String,
        model_name: String,
        /// How hard the model thinks right now; `None` when the runtime reports
        /// no selector at all.
        thinking_level: Option<ThinkingLevel>,
        /// Every selector the active model accepts, in the runtime's order
        /// (`auto`, then its efforts). Empty when the model does not think.
        thinking_levels: Vec<ThinkingLevel>,
    },
    /// The runtime's slash-command catalog changed.
    ///
    /// Sent at startup and whenever the set changes. A host that shows a command
    /// menu needs it; one that drops the frame leaves 122 commands invisible.
    CommandsAvailable {
        commands: Vec<SlashCommand>,
    },
    TurnStarted {
        turn_id: TurnId,
    },
    MessageUpdated {
        message_id: MessageId,
        role: MessageRole,
        patch: MessagePatch,
    },
    ToolCall {
        event: ToolCallEvent,
    },
    UiRequested {
        request: UiRequest,
    },
    TurnYielded {
        turn_id: TurnId,
        status: TurnStatus,
        usage: Option<UsageReport>,
    },
    SessionSettled,
    Subagent {
        event: SubagentEvent,
    },
    Notice {
        notice: Notice,
    },
    Stopped {
        reason: StopReason,
    },
    /// A frame the adapter did not recognise. Kept as data so the UI can show a
    /// diagnostic instead of crashing; the raw payload never enters components.
    Unknown {
        wire_type: String,
        payload: Value,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_states_are_running_and_starting() {
        assert!(ExecutionState::Running.is_active());
        assert!(ExecutionState::Starting.is_active());
        assert!(!ExecutionState::Idle.is_active());
        assert!(!ExecutionState::Paused.is_active());
    }

    #[test]
    fn waiting_on_user_covers_input_and_approval() {
        assert!(ExecutionState::AwaitingInput.is_waiting_on_user());
        assert!(ExecutionState::AwaitingApproval.is_waiting_on_user());
        assert!(!ExecutionState::Running.is_waiting_on_user());
    }

    #[test]
    fn resumable_states_are_paused_and_rate_limited() {
        assert!(ExecutionState::Paused.is_resumable());
        assert!(ExecutionState::RateLimited.is_resumable());
        assert!(!ExecutionState::Running.is_resumable());
        assert!(!ExecutionState::Stopped.is_resumable());
    }

    #[test]
    fn terminal_states_cannot_progress() {
        assert!(ExecutionState::Stopped.is_terminal());
        assert!(ExecutionState::Finished.is_terminal());
        assert!(ExecutionState::Failed.is_terminal());
        assert!(!ExecutionState::Running.is_terminal());
        assert!(!ExecutionState::Paused.is_terminal());
    }

    #[test]
    fn execution_state_serde_round_trip() {
        let state = ExecutionState::AwaitingApproval;
        let json = serde_json::to_string(&state).expect("serialises");
        assert_eq!(json, "\"awaiting-approval\"");
        let back: ExecutionState = serde_json::from_str(&json).expect("deserialises");
        assert_eq!(back, state);
    }
}
