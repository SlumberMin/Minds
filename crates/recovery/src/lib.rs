//! Recovery policy engine (roadmap Phase 4).
//!
//! This crate *decides*; it never executes anything. Given a classified
//! failure (see `minds_agent_trace::ErrorCategory`), the tool's idempotency
//! declaration, and the recent failure history, it answers one question:
//! what should happen next — retry, fix the arguments, repair the
//! environment, ask again, or escalate to the user?
//!
//! Safety rules, in order:
//! 1. Automatic retry requires the tool to declare itself idempotent.
//!    Re-issuing a timed-out non-idempotent call can duplicate its effect
//!    (the first attempt may have completed server-side), so transient
//!    categories alone never justify a blind retry.
//! 2. Attempts are capped per error fingerprint inside a time window, so a
//!    persistently failing call cannot loop forever.
//! 3. Everything that is not a safe retry escalates with a reason; the
//!    caller (gateway, UI) decides how to surface it. The trace records the
//!    suggested action via `RecoveryAction` on the span error.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use minds_agent_trace::{ErrorCategory, RecoveryAction};

/// Fingerprint one failure: category + normalized message.
///
/// Normalization lowercases, collapses whitespace, and replaces digit runs
/// with `#`, so "timeout after 120000ms" and "timeout after 45000ms" share a
/// fingerprint while different failures stay apart.
pub fn fingerprint(category: ErrorCategory, message: &str) -> u64 {
    let mut normalized = String::with_capacity(message.len());
    let mut last_was_space = true;
    let mut last_was_digit = false;
    for ch in message.chars() {
        if ch.is_ascii_digit() {
            if !last_was_digit {
                normalized.push('#');
            }
            last_was_digit = true;
            last_was_space = false;
        } else if ch.is_whitespace() {
            if !last_was_space {
                normalized.push(' ');
            }
            last_was_space = true;
            last_was_digit = false;
        } else {
            normalized.push(ch.to_ascii_lowercase());
            last_was_space = false;
            last_was_digit = false;
        }
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    category.code().hash(&mut hasher);
    normalized.trim().hash(&mut hasher);
    hasher.finish()
}

/// Limits for automatic recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryPolicy {
    /// Maximum total attempts (initial call + retries) per fingerprint
    /// within the window.
    pub max_attempts: u32,
    /// How long attempts stay counted. After the window passes, the same
    /// failure gets a fresh budget.
    pub window: Duration,
}

impl Default for RecoveryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            window: Duration::from_secs(120),
        }
    }
}

/// One failure presented for a decision.
#[derive(Debug, Clone, Copy)]
pub struct RecoveryRequest<'a> {
    pub category: ErrorCategory,
    pub message: &'a str,
    /// Whether the tool declares itself safe to re-issue unchanged
    /// (`idempotent_hint` on the manifest).
    pub idempotent: bool,
}

/// The engine's answer for one failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryDecision {
    pub action: RecoveryAction,
    /// Fingerprint the decision was counted against.
    pub fingerprint: u64,
    /// Attempt number this decision belongs to (1 = first failure).
    pub attempt: u32,
    /// The configured cap this attempt was judged against.
    pub max_attempts: u32,
    /// One-line reason, safe to show a user.
    pub reason: String,
}

impl RecoveryDecision {
    /// Whether the caller may re-issue the call unchanged right now.
    pub fn should_retry(&self) -> bool {
        self.action == RecoveryAction::Retry
    }
}

#[derive(Debug)]
struct AttemptRecord {
    count: u32,
    last_seen: Instant,
}

/// Stateful decision engine: counts attempts per fingerprint.
#[derive(Debug)]
pub struct RecoveryEngine {
    policy: RecoveryPolicy,
    attempts: HashMap<u64, AttemptRecord>,
}

impl Default for RecoveryEngine {
    fn default() -> Self {
        Self::new(RecoveryPolicy::default())
    }
}

impl RecoveryEngine {
    pub fn new(policy: RecoveryPolicy) -> Self {
        Self {
            policy,
            attempts: HashMap::new(),
        }
    }

    pub fn policy(&self) -> &RecoveryPolicy {
        &self.policy
    }

    /// Register one failure and decide what happens next.
    pub fn decide(&mut self, request: &RecoveryRequest<'_>) -> RecoveryDecision {
        let now = Instant::now();
        let fp = fingerprint(request.category, request.message);

        let record = self.attempts.entry(fp).or_insert_with(|| AttemptRecord {
            count: 0,
            last_seen: now,
        });
        if now.duration_since(record.last_seen) > self.policy.window {
            record.count = 0;
        }
        record.count += 1;
        record.last_seen = now;
        let attempt = record.count;
        let max_attempts = self.policy.max_attempts.max(1);

        let (action, reason) = if attempt > max_attempts {
            (
                RecoveryAction::EscalatedToUser,
                format!("已达最大重试次数（{max_attempts} 次）"),
            )
        } else {
            self.action_for(request, attempt, max_attempts)
        };

        RecoveryDecision {
            action,
            fingerprint: fp,
            attempt,
            max_attempts,
            reason,
        }
    }

    fn action_for(
        &self,
        request: &RecoveryRequest<'_>,
        _attempt: u32,
        _max_attempts: u32,
    ) -> (RecoveryAction, String) {
        match request.category {
            ErrorCategory::Timeout
            | ErrorCategory::DependencyUnavailable
            | ErrorCategory::ProviderFailure
            | ErrorCategory::ExecutionFailure => {
                if request.idempotent {
                    (RecoveryAction::Retry, "瞬态失败且工具声明幂等".into())
                } else {
                    (
                        RecoveryAction::EscalatedToUser,
                        "失败可能已产生副作用，工具未声明幂等，不自动重试".into(),
                    )
                }
            }
            ErrorCategory::InvalidArguments => (
                RecoveryAction::CorrectedArguments,
                "参数不合法，需要修正参数后重新调用".into(),
            ),
            ErrorCategory::EnvironmentMissing => (
                RecoveryAction::RepairedEnvironment,
                "运行环境缺失，需要先修复环境".into(),
            ),
            ErrorCategory::PermissionDenied => (
                RecoveryAction::ApprovedAfterDenial,
                "需要用户确认后才能继续".into(),
            ),
            ErrorCategory::ToolNotFound | ErrorCategory::Cancelled | ErrorCategory::Unknown => {
                (RecoveryAction::EscalatedToUser, "无法自动恢复".into())
            }
        }
    }

    /// Attempts counted for one fingerprint inside the current window (0 if none).
    pub fn attempts_for(&self, fp: u64) -> u32 {
        self.attempts.get(&fp).map_or(0, |record| {
            if record.last_seen.elapsed() > self.policy.window {
                0
            } else {
                record.count
            }
        })
    }

    /// Forget all attempt history.
    pub fn reset(&mut self) {
        self.attempts.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(category: ErrorCategory, message: &str, idempotent: bool) -> RecoveryRequest<'_> {
        RecoveryRequest {
            category,
            message,
            idempotent,
        }
    }

    #[test]
    fn fingerprint_ignores_digit_variation() {
        let a = fingerprint(ErrorCategory::Timeout, "timed out after 120000ms");
        let b = fingerprint(ErrorCategory::Timeout, "Timed  Out after 45000ms");
        assert_eq!(a, b);
        let c = fingerprint(ErrorCategory::ExecutionFailure, "timed out after 120000ms");
        assert_ne!(a, c);
    }

    #[test]
    fn retries_only_when_idempotent() {
        let mut engine = RecoveryEngine::default();
        let retry = engine.decide(&request(ErrorCategory::Timeout, "timed out", true));
        assert!(retry.should_retry());
        let escalate = engine.decide(&request(ErrorCategory::Timeout, "timed out", false));
        // Different idempotency does not change the fingerprint, so this is
        // attempt 2 — still escalated, for the safety reason.
        assert_eq!(escalate.action, RecoveryAction::EscalatedToUser);
        assert!(escalate.reason.contains("幂等"));
    }

    #[test]
    fn attempt_cap_escalates() {
        let mut engine = RecoveryEngine::new(RecoveryPolicy {
            max_attempts: 2,
            window: Duration::from_secs(60),
        });
        let first = engine.decide(&request(ErrorCategory::ProviderFailure, "503", true));
        assert!(first.should_retry());
        let second = engine.decide(&request(ErrorCategory::ProviderFailure, "503", true));
        assert!(second.should_retry());
        let third = engine.decide(&request(ErrorCategory::ProviderFailure, "503", true));
        assert_eq!(third.action, RecoveryAction::EscalatedToUser);
        assert_eq!(third.attempt, 3);
        assert!(third.reason.contains("最大重试"));
    }

    #[test]
    fn non_retryable_categories_suggest_their_action() {
        let mut engine = RecoveryEngine::default();
        assert_eq!(
            engine
                .decide(&request(ErrorCategory::InvalidArguments, "bad arg", true))
                .action,
            RecoveryAction::CorrectedArguments
        );
        assert_eq!(
            engine
                .decide(&request(
                    ErrorCategory::EnvironmentMissing,
                    "missing file",
                    true
                ))
                .action,
            RecoveryAction::RepairedEnvironment
        );
        assert_eq!(
            engine
                .decide(&request(ErrorCategory::PermissionDenied, "denied", true))
                .action,
            RecoveryAction::ApprovedAfterDenial
        );
        assert_eq!(
            engine
                .decide(&request(ErrorCategory::Cancelled, "cancelled", true))
                .action,
            RecoveryAction::EscalatedToUser
        );
    }

    #[test]
    fn different_failures_have_separate_budgets() {
        let mut engine = RecoveryEngine::new(RecoveryPolicy {
            max_attempts: 1,
            window: Duration::from_secs(60),
        });
        assert!(
            engine
                .decide(&request(ErrorCategory::Timeout, "alpha", true))
                .should_retry()
        );
        // A different message is a different fingerprint with its own budget.
        assert!(
            engine
                .decide(&request(ErrorCategory::Timeout, "beta", true))
                .should_retry()
        );
        // The first fingerprint is now exhausted.
        assert!(
            !engine
                .decide(&request(ErrorCategory::Timeout, "alpha", true))
                .should_retry()
        );
    }

    #[test]
    fn reset_clears_history() {
        let mut engine = RecoveryEngine::default();
        let fp = fingerprint(ErrorCategory::Timeout, "timed out");
        engine.decide(&request(ErrorCategory::Timeout, "timed out", true));
        assert_eq!(engine.attempts_for(fp), 1);
        engine.reset();
        assert_eq!(engine.attempts_for(fp), 0);
    }
}
