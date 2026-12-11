//! Tool result — the standardized output from a tool execution.
//!
//! Every tool returns a `ToolResult`, whether it succeeded or failed. The
//! `IsError` convention from Windows MCP Server: expected failures (file not
//! found, bad argument) are `ToolStatus::Error` with a model-readable message;
//! infrastructure faults (process crash, network disconnect) are also
//! `ToolStatus::Error` but with technical detail. Rust `Err` is reserved for
//! the execution framework itself breaking down.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::artifact::Artifact;

/// The outcome of a tool execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    /// Whether the tool succeeded, failed, was cancelled, or timed out.
    pub status: ToolStatus,
    /// The content produced by the tool (text, json, image references, etc.).
    pub content: Vec<ToolContent>,
    /// Execution metadata (timing, exit code, version).
    pub metadata: ToolMetadata,
    /// Binary or large content stored as artifacts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<Artifact>,
}

/// The outcome category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ToolStatus {
    /// Tool completed successfully.
    Success,
    /// Tool encountered an error. The error is model-readable.
    Error {
        /// Machine-readable error code, e.g. "file-not-found", "invalid-argument".
        code: String,
        /// Whether the caller can recover by retrying or changing arguments.
        recoverable: bool,
    },
    /// Tool was cancelled by the caller.
    Cancelled,
    /// Tool exceeded its timeout.
    TimedOut,
}

/// A piece of content in a tool result.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ToolContent {
    /// Plain text content.
    Text { text: String },
    /// Structured JSON data.
    Json { data: Value },
    /// Reference to an image artifact.
    Image { artifact_id: String },
    /// Reference to a file artifact.
    File { artifact_id: String },
    /// Reference to an external resource by URI.
    Resource { uri: String },
}

/// Metadata about the execution.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolMetadata {
    /// How long the execution took, in milliseconds.
    pub duration_ms: u64,
    /// Exit code, if the tool ran a process.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The tool version that executed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    /// Which executor backend ran the tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
}

impl ToolResult {
    /// Create a successful text result.
    pub fn text(text: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            status: ToolStatus::Success,
            content: vec![ToolContent::Text { text: text.into() }],
            metadata: ToolMetadata {
                duration_ms,
                ..Default::default()
            },
            artifacts: vec![],
        }
    }

    /// Create a successful JSON result.
    pub fn json(data: Value, duration_ms: u64) -> Self {
        Self {
            status: ToolStatus::Success,
            content: vec![ToolContent::Json { data }],
            metadata: ToolMetadata {
                duration_ms,
                ..Default::default()
            },
            artifacts: vec![],
        }
    }

    /// Create an error result with a model-readable message.
    pub fn error(code: impl Into<String>, message: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            status: ToolStatus::Error {
                code: code.into(),
                recoverable: true,
            },
            content: vec![ToolContent::Text {
                text: message.into(),
            }],
            metadata: ToolMetadata {
                duration_ms,
                ..Default::default()
            },
            artifacts: vec![],
        }
    }

    /// Create a non-recoverable error result.
    pub fn fatal_error(
        code: impl Into<String>,
        message: impl Into<String>,
        duration_ms: u64,
    ) -> Self {
        Self {
            status: ToolStatus::Error {
                code: code.into(),
                recoverable: false,
            },
            content: vec![ToolContent::Text {
                text: message.into(),
            }],
            metadata: ToolMetadata {
                duration_ms,
                ..Default::default()
            },
            artifacts: vec![],
        }
    }

    /// Create a cancelled result.
    pub fn cancelled(duration_ms: u64) -> Self {
        Self {
            status: ToolStatus::Cancelled,
            content: vec![],
            metadata: ToolMetadata {
                duration_ms,
                ..Default::default()
            },
            artifacts: vec![],
        }
    }

    /// Create a timed-out result.
    pub fn timed_out(duration_ms: u64) -> Self {
        Self {
            status: ToolStatus::TimedOut,
            content: vec![ToolContent::Text {
                text: "Tool execution timed out".into(),
            }],
            metadata: ToolMetadata {
                duration_ms,
                ..Default::default()
            },
            artifacts: vec![],
        }
    }

    /// Whether the execution was successful.
    pub fn is_success(&self) -> bool {
        matches!(self.status, ToolStatus::Success)
    }

    /// The primary text content, if any.
    pub fn text_content(&self) -> Option<&str> {
        self.content.iter().find_map(|c| match c {
            ToolContent::Text { text } => Some(text.as_str()),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn text_result_is_success() {
        let result = ToolResult::text("hello", 42);
        assert!(result.is_success());
        assert_eq!(result.text_content(), Some("hello"));
        assert_eq!(result.metadata.duration_ms, 42);
    }

    #[test]
    fn error_result_is_not_success() {
        let result = ToolResult::error("not-found", "file does not exist", 10);
        assert!(!result.is_success());
        assert_eq!(result.text_content(), Some("file does not exist"));
    }

    #[test]
    fn json_result_preserves_data() {
        let data = json!({"key": "value"});
        let result = ToolResult::json(data.clone(), 5);
        assert!(result.is_success());
        match &result.content[0] {
            ToolContent::Json { data: d } => assert_eq!(d, &data),
            _ => panic!("expected JSON content"),
        }
    }

    #[test]
    fn result_round_trips_through_json() {
        let result = ToolResult::text("test", 100);
        let json = serde_json::to_string(&result).unwrap();
        let parsed: ToolResult = serde_json::from_str(&json).unwrap();
        assert!(parsed.is_success());
        assert_eq!(parsed.text_content(), Some("test"));
    }

    #[test]
    fn cancelled_and_timed_out() {
        let cancelled = ToolResult::cancelled(50);
        assert_eq!(cancelled.status, ToolStatus::Cancelled);

        let timed_out = ToolResult::timed_out(30000);
        assert_eq!(timed_out.status, ToolStatus::TimedOut);
    }
}
