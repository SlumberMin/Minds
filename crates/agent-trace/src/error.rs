//! Structured error classification for trace spans (roadmap Phase 1).
//!
//! The legacy free-text `kind` on [`crate::SpanError`] stays for backward
//! compatibility with existing rows and the frontend; `category` is the
//! machine-readable class. Classification is deliberately conservative: it
//! only claims a category when the message, the exit code, or the tool result
//! carries clear evidence, and falls back to `unknown` instead of guessing.

use serde::{Deserialize, Serialize};

/// Ten-category error taxonomy (A–J). Serializes as the letter so new rows
/// stay compact and the frontend can map letters to labels in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCategory {
    /// A — the model asked for the wrong arguments.
    InvalidArguments,
    /// B — the tool does not exist or is not registered.
    ToolNotFound,
    /// C — the host refused the call (approval denied, sandbox, policy).
    PermissionDenied,
    /// D — the call exceeded its time budget.
    Timeout,
    /// E — the call was cancelled by the user or the runtime.
    Cancelled,
    /// F — the tool process failed (non-zero exit, crash, panic).
    ExecutionFailure,
    /// G — a downstream service or network dependency failed.
    DependencyUnavailable,
    /// H — the model/provider stream failed before a tool call could run.
    ProviderFailure,
    /// I — the surrounding environment is missing something (file, binary, cwd).
    EnvironmentMissing,
    /// J — none of the above could be established from the evidence.
    Unknown,
}

impl ErrorCategory {
    /// Stable single-letter code used in storage and the UI.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidArguments => "A",
            Self::ToolNotFound => "B",
            Self::PermissionDenied => "C",
            Self::Timeout => "D",
            Self::Cancelled => "E",
            Self::ExecutionFailure => "F",
            Self::DependencyUnavailable => "G",
            Self::ProviderFailure => "H",
            Self::EnvironmentMissing => "I",
            Self::Unknown => "J",
        }
    }

    /// Human-readable label for dashboards and tooltips.
    pub fn label(&self) -> &'static str {
        match self {
            Self::InvalidArguments => "参数无效",
            Self::ToolNotFound => "工具不存在",
            Self::PermissionDenied => "权限拒绝",
            Self::Timeout => "超时",
            Self::Cancelled => "已取消",
            Self::ExecutionFailure => "执行失败",
            Self::DependencyUnavailable => "依赖不可用",
            Self::ProviderFailure => "模型服务失败",
            Self::EnvironmentMissing => "环境缺失",
            Self::Unknown => "未知",
        }
    }

    /// All categories in code order (A–J).
    pub const ALL: [Self; 10] = [
        Self::InvalidArguments,
        Self::ToolNotFound,
        Self::PermissionDenied,
        Self::Timeout,
        Self::Cancelled,
        Self::ExecutionFailure,
        Self::DependencyUnavailable,
        Self::ProviderFailure,
        Self::EnvironmentMissing,
        Self::Unknown,
    ];

    /// Parse a stored letter back. Unknown letters degrade to `Unknown` so a
    /// newer writer's rows never break an older reader.
    pub fn from_code(code: &str) -> Self {
        match code {
            "A" => Self::InvalidArguments,
            "B" => Self::ToolNotFound,
            "C" => Self::PermissionDenied,
            "D" => Self::Timeout,
            "E" => Self::Cancelled,
            "F" => Self::ExecutionFailure,
            "G" => Self::DependencyUnavailable,
            "H" => Self::ProviderFailure,
            "I" => Self::EnvironmentMissing,
            _ => Self::Unknown,
        }
    }

    /// Whether a retry is plausible for this category. Permission and
    /// not-found errors need a change of circumstances, not a blind retry.
    pub fn retryable(&self) -> bool {
        matches!(
            self,
            Self::Timeout
                | Self::DependencyUnavailable
                | Self::ProviderFailure
                | Self::ExecutionFailure
        )
    }
}

/// What the host did about the failure, when anything was done. Recorded on
/// the span so the dashboard can tell a recovered call from a bare failure.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryAction {
    #[default]
    /// Nothing was attempted.
    None,
    /// The same call was retried unchanged.
    Retry,
    /// Arguments were corrected and the call re-issued.
    CorrectedArguments,
    /// The environment was repaired (dependency installed, path fixed) first.
    RepairedEnvironment,
    /// The user approved a previously denied call.
    ApprovedAfterDenial,
    /// The failure was handed to the user without automatic recovery.
    EscalatedToUser,
}

impl RecoveryAction {
    /// Stable storage string.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Retry => "retry",
            Self::CorrectedArguments => "corrected-arguments",
            Self::RepairedEnvironment => "repaired-environment",
            Self::ApprovedAfterDenial => "approved-after-denial",
            Self::EscalatedToUser => "escalated-to-user",
        }
    }

    /// Parse a stored value. Unknown values degrade to `None`.
    pub fn from_storage_str(value: &str) -> Self {
        match value {
            "retry" => Self::Retry,
            "corrected-arguments" => Self::CorrectedArguments,
            "repaired-environment" => Self::RepairedEnvironment,
            "approved-after-denial" => Self::ApprovedAfterDenial,
            "escalated-to-user" => Self::EscalatedToUser,
            _ => Self::None,
        }
    }
}

/// Evidence available at the moment a span fails. Every field is optional:
/// classification must work from whatever the observer actually saw.
#[derive(Debug, Default, Clone, Copy)]
pub struct ErrorEvidence<'a> {
    /// Free-text error message from the runtime or executor.
    pub message: Option<&'a str>,
    /// Machine-readable code from the tool result, when present.
    pub code: Option<&'a str>,
    /// Process exit code, when the tool ran a process.
    pub exit_code: Option<i32>,
    /// Whether the tool result itself declared the failure recoverable.
    pub recoverable: Option<bool>,
}

/// Classify one failure from the evidence at hand.
///
/// Matching is substring-based on lowercased code/message because errors
/// arrive from several runtimes with their own wording; a miss degrades to
/// `ExecutionFailure` when a non-zero exit code proves a process failure, and
/// to `Unknown` otherwise.
pub fn classify(evidence: &ErrorEvidence<'_>) -> ErrorCategory {
    let code = evidence.code.unwrap_or_default().to_ascii_lowercase();
    let message = evidence.message.unwrap_or_default().to_ascii_lowercase();
    let haystack = format!("{code} {message}");

    let has = |needle: &str| haystack.contains(needle);

    if has("cancel") || has("abort") {
        return ErrorCategory::Cancelled;
    }
    if has("timed out") || has("timeout") || has("deadline") {
        return ErrorCategory::Timeout;
    }
    if has("permission denied")
        || has("access denied")
        || has("not authorized")
        || has("approval")
        || code == "permission-denied"
    {
        return ErrorCategory::PermissionDenied;
    }
    if has("tool not found")
        || has("unknown tool")
        || has("no such tool")
        || code == "tool-not-found"
    {
        return ErrorCategory::ToolNotFound;
    }
    if has("invalid argument")
        || has("invalid_argument")
        || has("missing required")
        || has("schema validation")
        || code == "invalid-argument"
    {
        return ErrorCategory::InvalidArguments;
    }
    if has("command not found")
        || matches!(evidence.exit_code, Some(127 | 9009))
        || has("no such file")
        || has("not found: ")
        || has("enoent")
        || has("is not recognized")
        || has("cannot find the path")
    {
        return ErrorCategory::EnvironmentMissing;
    }
    if has("econnreset")
        || has("connection refused")
        || has("connection reset")
        || has("network")
        || has("503")
        || has("502")
        || has("temporarily unavailable")
    {
        return ErrorCategory::DependencyUnavailable;
    }
    if code.starts_with("model.")
        || has("regionerror")
        || has("rate limit")
        || has("429")
        || has("overloaded")
        || has("provider")
        || has("stream")
    {
        return ErrorCategory::ProviderFailure;
    }
    if evidence.exit_code.is_some_and(|exit| exit != 0) {
        return ErrorCategory::ExecutionFailure;
    }
    ErrorCategory::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify_message(message: &str) -> ErrorCategory {
        classify(&ErrorEvidence {
            message: Some(message),
            ..Default::default()
        })
    }

    #[test]
    fn codes_round_trip() {
        for category in ErrorCategory::ALL {
            assert_eq!(ErrorCategory::from_code(category.code()), category);
        }
        assert_eq!(ErrorCategory::from_code("Z"), ErrorCategory::Unknown);
        assert_eq!(ErrorCategory::from_code(""), ErrorCategory::Unknown);
    }

    #[test]
    fn recovery_action_round_trips() {
        for action in [
            RecoveryAction::None,
            RecoveryAction::Retry,
            RecoveryAction::CorrectedArguments,
            RecoveryAction::RepairedEnvironment,
            RecoveryAction::ApprovedAfterDenial,
            RecoveryAction::EscalatedToUser,
        ] {
            assert_eq!(RecoveryAction::from_storage_str(action.as_str()), action);
        }
        assert_eq!(
            RecoveryAction::from_storage_str("bogus"),
            RecoveryAction::None
        );
    }

    #[test]
    fn classifies_each_category() {
        assert_eq!(
            classify_message("missing required parameter: path"),
            ErrorCategory::InvalidArguments
        );
        assert_eq!(
            classify_message("tool not found: bash"),
            ErrorCategory::ToolNotFound
        );
        assert_eq!(
            classify_message("permission denied by policy"),
            ErrorCategory::PermissionDenied
        );
        assert_eq!(
            classify_message("execution timed out after 120000ms"),
            ErrorCategory::Timeout
        );
        assert_eq!(
            classify_message("operation cancelled by user"),
            ErrorCategory::Cancelled
        );
        assert_eq!(
            classify(&ErrorEvidence {
                exit_code: Some(2),
                ..Default::default()
            }),
            ErrorCategory::ExecutionFailure
        );
        assert_eq!(
            classify_message("connection refused to 127.0.0.1:8888"),
            ErrorCategory::DependencyUnavailable
        );
        assert_eq!(
            classify_message("429 rate limit exceeded"),
            ErrorCategory::ProviderFailure
        );
        assert_eq!(
            classify_message("no such file or directory"),
            ErrorCategory::EnvironmentMissing
        );
        assert_eq!(
            classify_message("something odd happened"),
            ErrorCategory::Unknown
        );
    }

    #[test]
    fn machine_code_wins_over_vague_message() {
        let category = classify(&ErrorEvidence {
            message: Some("failed"),
            code: Some("permission-denied"),
            ..Default::default()
        });
        assert_eq!(category, ErrorCategory::PermissionDenied);
    }

    #[test]
    fn retryable_categories_are_the_transient_ones() {
        assert!(ErrorCategory::Timeout.retryable());
        assert!(ErrorCategory::DependencyUnavailable.retryable());
        assert!(ErrorCategory::ProviderFailure.retryable());
        assert!(ErrorCategory::ExecutionFailure.retryable());
        assert!(!ErrorCategory::PermissionDenied.retryable());
        assert!(!ErrorCategory::ToolNotFound.retryable());
        assert!(!ErrorCategory::Cancelled.retryable());
        assert!(!ErrorCategory::Unknown.retryable());
    }
}
