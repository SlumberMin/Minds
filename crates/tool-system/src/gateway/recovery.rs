//! Classify failures and ask the per-call recovery engine whether to retry.

use minds_agent_trace::{ErrorCategory, ErrorEvidence};
use minds_recovery::{RecoveryEngine, RecoveryRequest};

use crate::executor::ToolError;
use crate::result::{ToolResult, ToolStatus};

/// Ask the (per-call) recovery engine whether this failure may be re-issued.
/// Registration happens on every failure so the attempt cap is real.
pub(super) fn should_retry(
    engine: &mut RecoveryEngine,
    category: ErrorCategory,
    message: &str,
    idempotent: bool,
) -> bool {
    engine
        .decide(&RecoveryRequest {
            category,
            message,
            idempotent,
        })
        .should_retry()
}

/// Classify a failed tool result, if it failed.
pub(super) fn failure_of_result(result: &ToolResult) -> Option<(ErrorCategory, String)> {
    let ToolStatus::Error { code, recoverable } = &result.status else {
        return None;
    };
    let message = result
        .content
        .iter()
        .find_map(|content| match content {
            crate::result::ToolContent::Text { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| code.clone());
    let category = minds_agent_trace::error::classify(&ErrorEvidence {
        message: Some(&message),
        code: Some(code),
        exit_code: result.metadata.exit_code,
        recoverable: Some(*recoverable),
    });
    Some((category, message))
}

/// Classify an executor error into category + model-readable message.
pub(super) fn failure_of_error(error: &ToolError) -> (ErrorCategory, String) {
    let (message, code): (String, Option<&str>) = match error {
        ToolError::NotFound(_) => ("tool not found".into(), Some("tool-not-found")),
        ToolError::ValidationFailed(_) => {
            ("schema validation failed".into(), Some("invalid-argument"))
        }
        ToolError::PermissionDenied(_) => ("permission denied".into(), Some("permission-denied")),
        ToolError::TimedOut(_) => ("execution timed out".into(), Some("timeout")),
        ToolError::Cancelled => ("execution cancelled".into(), Some("cancelled")),
        ToolError::Executor(detail) => (detail.clone(), None),
    };
    let category = minds_agent_trace::error::classify(&ErrorEvidence {
        message: Some(&message),
        code,
        exit_code: None,
        recoverable: None,
    });
    (category, message)
}
