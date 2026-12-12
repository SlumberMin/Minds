//! Agent Trace data model for Minds.
//!
//! Records what an agent did during a session as a tree of timed spans,
//! following the OpenTelemetry GenAI semantic conventions for attribute names
//! (but not the SDK — the desktop app stores traces in SQLite, not a
//! collector). Each conversation turn produces one [`Trace`] containing
//! [`Span`]s for the agent loop, each model generation, each tool call, and
//! each approval request.
//!
//! The span kind taxonomy covers ten variants: the six OpenInference kinds
//! (Agent, Chain, Tool, Retriever, Embedding, LLM-as-Generation), three
//! observability kinds (Guardrail, Evaluator, Event), and one Minds-specific
//! kind — [`SpanKind::Approval`] — for the human-in-the-loop pause that no
//! other taxonomy models.

use serde::{Deserialize, Serialize};

pub mod error;
pub mod recorder;
pub mod sanitize;
pub mod storage;

pub use error::{ErrorCategory, ErrorEvidence, RecoveryAction};

pub type TraceId = String;
pub type SpanId = String;
pub type SessionId = String;

/// Microsecond timestamp, measured against the Unix epoch.
///
/// Wall-clock nanoseconds are overkill for UI timelines; microseconds fit
/// comfortably in an i64 and match the SQLite column type without overflow.
pub type Timestamp = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpanStatus {
    Unset,
    Ok,
    Error,
}

/// What a span represents. Each variant that carries attributes has its own
/// struct so the schema is self-describing — a Generation span always has a
/// model name, a Tool span always has a tool name, and so on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum SpanKind {
    Agent,
    Chain,
    Generation(GenerationAttrs),
    Tool(ToolAttrs),
    Approval(ApprovalAttrs),
    Retriever(RetrieverAttrs),
    Embedding(EmbeddingAttrs),
    Guardrail,
    Evaluator(EvaluatorAttrs),
    Event,
}

impl SpanKind {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Chain => "chain",
            Self::Generation(_) => "generation",
            Self::Tool(_) => "tool",
            Self::Approval(_) => "approval",
            Self::Retriever(_) => "retriever",
            Self::Embedding(_) => "embedding",
            Self::Guardrail => "guardrail",
            Self::Evaluator(_) => "evaluator",
            Self::Event => "event",
        }
    }
}

/// LLM call attributes, following `gen_ai.*` naming.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationAttrs {
    pub provider: String,
    pub model_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolAttrs {
    pub tool_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub is_error: bool,
}

/// A human-in-the-loop approval round. Not modelled by OTel or OpenInference;
/// Minds adds it because the pause-for-approval is the most expensive step in
/// any agent loop and the one users most want to audit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalAttrs {
    pub tool_name: String,
    pub approved: bool,
    /// How long the user took to decide, in microseconds.
    pub wait_duration_us: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrieverAttrs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub result_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingAttrs {
    pub provider: String,
    pub model_name: String,
    pub token_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatorAttrs {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
}

/// Inline content for a span's input or output.
///
/// Small payloads (< 4 KB) live directly in the span row; larger ones are
/// stored in a separate `span_content` table and referenced by key. The
/// recorder decides which path to take; readers see the same shape either way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanContent {
    /// `inline` for embedded JSON, `ref` for a span_content key.
    pub source: ContentSource,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentSource {
    Inline,
    Ref,
}

/// Threshold above which content is offloaded to the `span_content` table.
pub const INLINE_CONTENT_LIMIT: usize = 4096;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanEvent {
    pub name: String,
    pub timestamp: Timestamp,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub attributes: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanError {
    /// Legacy free-text kind (e.g. `"tool-error"`, `"exit-code"`). Kept for
    /// backward compatibility with older rows and the frontend; prefer
    /// `category` for anything new.
    pub kind: String,
    pub message: String,
    /// Structured category (A–J). Defaults to `Unknown` when reading rows
    /// written before classification existed.
    #[serde(
        default = "unknown_category",
        skip_serializing_if = "is_unknown_category"
    )]
    pub category: ErrorCategory,
    /// Recovery action taken after the failure, if any.
    #[serde(default, skip_serializing_if = "is_none_recovery")]
    pub recovery_action: RecoveryAction,
}

fn unknown_category() -> ErrorCategory {
    ErrorCategory::Unknown
}

fn is_unknown_category(category: &ErrorCategory) -> bool {
    *category == ErrorCategory::Unknown
}

fn is_none_recovery(action: &RecoveryAction) -> bool {
    *action == RecoveryAction::None
}

impl SpanError {
    /// Build an error from evidence, classifying the category in one step.
    pub fn from_evidence(
        kind: impl Into<String>,
        message: impl Into<String>,
        evidence: &ErrorEvidence<'_>,
    ) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            category: error::classify(evidence),
            recovery_action: RecoveryAction::None,
        }
    }

    /// Convenience constructor for the common case where only a message and
    /// exit code are known.
    pub fn tool_failure(message: impl Into<String>, exit_code: Option<i32>) -> Self {
        Self::from_evidence(
            "tool-error",
            message,
            &ErrorEvidence {
                exit_code,
                ..Default::default()
            },
        )
    }
}

/// A single recorded trace: one agent turn, one tool-using conversation, or
/// one batch run. Contains a tree of spans linked by `parent_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trace {
    pub id: TraceId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub started_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    pub status: TraceStatus,
}

/// One unit of work within a trace. Spans form a tree via `parent_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub id: SpanId,
    pub trace_id: TraceId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<SpanId>,
    pub kind: SpanKind,
    pub name: String,
    pub status: SpanStatus,
    pub started_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<SpanContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<SpanContent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<SpanEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<SpanError>,
    /// Mirror of `error.category` for rows written before the migration —
    /// `None` until a failure is classified. Kept in sync by the builders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_category: Option<ErrorCategory>,
    /// Mirror of `error.recovery_action`, present only when recovery ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_action: Option<RecoveryAction>,
}

/// A span being built. Collects attributes incrementally and freezes into a
/// [`Span`] when the work finishes.
#[derive(Debug, Clone)]
pub struct SpanBuilder {
    pub id: SpanId,
    pub trace_id: TraceId,
    pub parent_id: Option<SpanId>,
    pub kind: SpanKind,
    pub name: String,
    pub started_at: Timestamp,
    pub input: Option<SpanContent>,
    pub events: Vec<SpanEvent>,
}

impl SpanBuilder {
    pub fn finish(self, status: SpanStatus, output: Option<SpanContent>) -> Span {
        let finished_at = now_micros();
        Span {
            id: self.id,
            trace_id: self.trace_id,
            parent_id: self.parent_id,
            kind: self.kind,
            name: self.name,
            status,
            started_at: self.started_at,
            finished_at: Some(finished_at),
            input: self.input,
            output,
            events: self.events,
            error: None,
            error_category: None,
            recovery_action: None,
        }
    }

    pub fn finish_with_error(self, error: SpanError) -> Span {
        self.finish_with_error_and_recovery(error, RecoveryAction::None)
    }

    /// Finish with an error and record what recovery was attempted.
    pub fn finish_with_error_and_recovery(
        self,
        mut error: SpanError,
        recovery_action: RecoveryAction,
    ) -> Span {
        error.recovery_action = recovery_action;
        let error_category = error.category;
        let finished_at = now_micros();
        Span {
            id: self.id,
            trace_id: self.trace_id,
            parent_id: self.parent_id,
            kind: self.kind,
            name: self.name,
            status: SpanStatus::Error,
            started_at: self.started_at,
            finished_at: Some(finished_at),
            input: self.input,
            output: None,
            events: self.events,
            error: Some(error),
            error_category: Some(error_category),
            recovery_action: Some(recovery_action),
        }
    }
}

/// Microsecond wall-clock timestamp.
pub fn now_micros() -> Timestamp {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as Timestamp
}

/// Decide whether content should be stored inline or offloaded.
pub fn classify_content(value: &serde_json::Value) -> ContentSource {
    let serialized = serde_json::to_string(value).unwrap_or_default();
    if serialized.len() <= INLINE_CONTENT_LIMIT {
        ContentSource::Inline
    } else {
        ContentSource::Ref
    }
}

/// Build a [`SpanContent`] from a sanitized value, choosing inline or ref by size.
///
/// Every recorded payload passes through here, so this is the single
/// chokepoint that keeps credentials out of the trace database.
pub fn make_content(mut value: serde_json::Value) -> SpanContent {
    sanitize::sanitize_value(&mut value);
    let source = classify_content(&value);
    SpanContent { source, value }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_kind_tag_matches_serde_name() {
        assert_eq!(SpanKind::Agent.tag(), "agent");
        assert_eq!(
            SpanKind::Generation(GenerationAttrs {
                provider: "openai".into(),
                model_name: "gpt-4".into(),
                input_tokens: None,
                output_tokens: None,
                cache_read_tokens: None,
                cache_write_tokens: None,
                cost: None,
                finish_reason: None,
            })
            .tag(),
            "generation"
        );
        assert_eq!(
            SpanKind::Approval(ApprovalAttrs {
                tool_name: "bash".into(),
                approved: true,
                wait_duration_us: 1_000_000,
            })
            .tag(),
            "approval"
        );
    }

    #[test]
    fn small_content_is_inline() {
        let value = serde_json::json!({"text": "hello"});
        assert_eq!(classify_content(&value), ContentSource::Inline);
    }

    #[test]
    fn large_content_is_a_reference() {
        let value = serde_json::json!({"text": "x".repeat(5000)});
        assert_eq!(classify_content(&value), ContentSource::Ref);
    }

    #[test]
    fn span_builder_produces_a_finished_span() {
        let builder = SpanBuilder {
            id: "span-1".into(),
            trace_id: "trace-1".into(),
            parent_id: None,
            kind: SpanKind::Agent,
            name: "agent-loop".into(),
            started_at: 1000,
            input: None,
            events: Vec::new(),
        };
        let span = builder.finish(SpanStatus::Ok, None);
        assert_eq!(span.status, SpanStatus::Ok);
        assert!(span.finished_at.is_some());
        assert!(span.finished_at.unwrap() >= span.started_at);
    }

    #[test]
    fn span_builder_error_sets_status() {
        let builder = SpanBuilder {
            id: "span-2".into(),
            trace_id: "trace-1".into(),
            parent_id: None,
            kind: SpanKind::Tool(ToolAttrs {
                tool_name: "bash".into(),
                exit_code: Some(1),
                is_error: true,
            }),
            name: "tool-call".into(),
            started_at: 2000,
            input: None,
            events: Vec::new(),
        };
        let span = builder.finish_with_error(SpanError {
            kind: "exit-code".into(),
            message: "exited with 1".into(),
            category: ErrorCategory::ExecutionFailure,
            recovery_action: RecoveryAction::None,
        });
        assert_eq!(span.status, SpanStatus::Error);
        assert!(span.error.is_some());
    }

    #[test]
    fn trace_serialises_round_trip() {
        let trace = Trace {
            id: "trace-1".into(),
            session_id: Some("session-1".into()),
            title: Some("test turn".into()),
            tags: vec!["test".into()],
            started_at: 1000,
            finished_at: Some(2000),
            status: TraceStatus::Completed,
        };
        let json = serde_json::to_string(&trace).expect("serialises");
        let back: Trace = serde_json::from_str(&json).expect("deserialises");
        assert_eq!(back.id, "trace-1");
        assert_eq!(back.status, TraceStatus::Completed);
    }
}
