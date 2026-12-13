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

mod dialog;
pub use dialog::*;
mod status;
pub use status::*;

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

#[cfg(test)]
mod tests;
