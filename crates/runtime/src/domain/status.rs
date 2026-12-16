//! Runtime query results and observable session status.
use super::*;

/// A host question that needs the runtime's own answer.
///
/// Unlike [`HostCommand`], which is fire-and-forget, a query is a round trip:
/// the caller blocks until the runtime answers. Keep this set small — anything
/// derivable from the session file belongs to the offline readers, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeQuery {
    /// Move a prewarmed process to an existing session and confirm its identity.
    AttachSession(String),
    /// Apply a session selector and return the configuration read back from the runtime.
    SetThinkingLevel(ThinkingLevel),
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
    ThinkingLevel(ThinkingLevel),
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
    /// None means the runtime did not report cache reads.
    pub cache_read_tokens: Option<i64>,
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
    Persistent,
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
