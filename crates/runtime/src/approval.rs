//! Host-side approval adjudication (ADR-0012, GitHub #4).
//!
//! An approval card is drawn by the renderer, but whether an answer may leave
//! is decided here. Three things are checked against the same request:
//!
//! - **option semantics** — the answer must name one of the request's own
//!   choices, and only an explicit denial needs no further review;
//! - **path rules** — the user's read / write / delete table, first match wins,
//!   combined with the global approval mode;
//! - **lifecycle hooks** — `PermissionRequest` scripts, run once, at answer time.
//!
//! The host can only tighten: it refuses to forward an approving answer, never
//! approves on the user's behalf and never rewrites what they chose.
//!
//! Nothing here knows about any runtime's wire format: the inputs are domain
//! types from [`crate::domain`] and hook specs from [`crate::hooks`].

use serde::{Deserialize, Serialize};

use crate::domain::{
    ApprovalChoice, ApprovalIntent, PathAccess, PathAccessKind, UiAnswer, UiRequest,
};
use crate::hooks::{HookDecision, HookEvent, HookInput, HookPath, HookReport, run_hooks};

mod rules;
pub use rules::*;

/// An approval the runtime is blocked on, as the host recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    pub request_id: String,
    pub tool: String,
    pub call_id: Option<String>,
    pub choices: Vec<ApprovalChoice>,
    pub paths: Vec<PathAccess>,
}

impl PendingApproval {
    pub fn from_request(request: &UiRequest) -> Option<Self> {
        let UiRequest::Approval {
            request_id,
            tool,
            call_id,
            choices,
            paths,
            ..
        } = request
        else {
            return None;
        };
        Some(Self {
            request_id: request_id.clone(),
            tool: tool.clone(),
            call_id: call_id.clone(),
            choices: choices.clone(),
            paths: paths.clone(),
        })
    }

    pub fn choice(&self, id: &str) -> Option<&ApprovalChoice> {
        self.choices.iter().find(|choice| choice.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathVerdict {
    pub path: String,
    pub access: PathAccessKind,
    pub decision: PathDecision,
    pub rule: Option<String>,
}

fn action_of(access: PathAccessKind) -> PathAction {
    match access {
        PathAccessKind::Read => PathAction::Read,
        PathAccessKind::Write => PathAction::Write,
    }
}

/// What the table says about every path the runtime named.
pub fn path_verdicts(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    opts: &MatchOptions,
) -> Vec<PathVerdict> {
    pending
        .paths
        .iter()
        .map(|entry| {
            let action = action_of(entry.access);
            let evaluation = evaluate(&policy.rules, &entry.path, action, opts);
            // The same decision function tool permissions use (S8); the
            // approval mode then adjusts it exactly as before.
            let verdict = decide::decide(&decide::DecisionInput {
                paths: vec![(evaluation.decision, entry.path.clone())],
                ..Default::default()
            });
            PathVerdict {
                path: entry.path.clone(),
                access: entry.access,
                decision: effective_decision(policy.mode, action, verdict.decision),
                rule: evaluation.rule,
            }
        })
        .collect()
}

/// What the card may show before the user answers: no hooks have run yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalPreview {
    pub paths: Vec<PathVerdict>,
    /// Choice ids the host would refuse; the card disables exactly these.
    pub blocked_choices: Vec<String>,
}

pub fn preview(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    opts: &MatchOptions,
) -> ApprovalPreview {
    let paths = path_verdicts(policy, pending, opts);
    let denied = paths
        .iter()
        .any(|verdict| verdict.decision == PathDecision::Deny);
    let blocked_choices = if denied {
        pending
            .choices
            .iter()
            .filter(|choice| choice.intent != ApprovalIntent::Deny)
            .map(|choice| choice.id.clone())
            .collect()
    } else {
        Vec::new()
    };
    ApprovalPreview {
        paths,
        blocked_choices,
    }
}

/// Why the host refused to forward an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "source",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Refusal {
    /// The answer named something that is not one of this request's choices.
    UnknownOption {
        value: String,
    },
    /// The answer's shape cannot answer an approval at all.
    UnexpectedAnswer,
    PathRule {
        path: String,
        rule: Option<String>,
    },
    Hook {
        hook_id: String,
        reason: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerReview {
    pub intent: ApprovalIntent,
    pub refusal: Option<Refusal>,
    pub paths: Vec<PathVerdict>,
    /// Present only when hooks actually ran.
    pub hooks: Option<HookReport>,
}

impl AnswerReview {
    pub fn forwarded(&self) -> bool {
        self.refusal.is_none()
    }
}

fn hook_input(pending: &PendingApproval, session_id: Option<&str>) -> HookInput {
    HookInput {
        event: HookEvent::PermissionRequest,
        session_id: session_id.map(str::to_owned),
        tool: Some(pending.tool.clone()),
        call_id: pending.call_id.clone(),
        paths: pending
            .paths
            .iter()
            .map(|entry| HookPath {
                access: match entry.access {
                    PathAccessKind::Read => "read".to_owned(),
                    PathAccessKind::Write => "write".to_owned(),
                },
                path: entry.path.clone(),
            })
            .collect(),
    }
}

/// Judge one answer against the request the host itself recorded.
///
/// Hooks run only when the answer could actually allow something: a denial is
/// forwarded untouched, and a path rule that already refuses needs no script.
/// Every call is recorded in the audit log ([`read_audit_log`]) — the log is a
/// sidecar that never intervenes.
pub fn review_answer(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    answer: &UiAnswer,
    opts: &MatchOptions,
    session_id: Option<&str>,
) -> AnswerReview {
    let result = review_answer_inner(policy, pending, answer, opts, session_id);
    record_audit(AuditEntry {
        timestamp_us: now_micros(),
        session_id: session_id.map(str::to_owned),
        request_id: pending.request_id.clone(),
        intent: result.intent,
        accepted: result.refusal.is_none(),
        refusal: result
            .refusal
            .as_ref()
            .map(|refusal| format!("{refusal:?}")),
    });
    result
}

fn review_answer_inner(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    answer: &UiAnswer,
    opts: &MatchOptions,
    session_id: Option<&str>,
) -> AnswerReview {
    let paths = path_verdicts(policy, pending, opts);
    let refused = |intent: ApprovalIntent, refusal: Refusal| AnswerReview {
        intent,
        refusal: Some(refusal),
        paths: paths.clone(),
        hooks: None,
    };

    if answer.request_id() != &pending.request_id {
        return refused(ApprovalIntent::Unknown, Refusal::UnexpectedAnswer);
    }

    let chosen = match answer {
        UiAnswer::Choice { value, .. } => match pending.choice(value) {
            Some(choice) => choice.clone(),
            None => {
                return refused(
                    ApprovalIntent::Unknown,
                    Refusal::UnknownOption {
                        value: value.clone(),
                    },
                );
            }
        },
        UiAnswer::Cancel { .. } => {
            return AnswerReview {
                intent: ApprovalIntent::Deny,
                refusal: None,
                paths,
                hooks: None,
            };
        }
        _ => return refused(ApprovalIntent::Unknown, Refusal::UnexpectedAnswer),
    };

    let intent = chosen.intent;
    if intent == ApprovalIntent::Deny {
        return AnswerReview {
            intent,
            refusal: None,
            paths,
            hooks: None,
        };
    }

    if let Some(verdict) = paths
        .iter()
        .find(|verdict| verdict.decision == PathDecision::Deny)
    {
        return refused(
            intent,
            Refusal::PathRule {
                path: verdict.path.clone(),
                rule: verdict.rule.clone(),
            },
        );
    }

    let report = run_hooks(&policy.hooks, &hook_input(pending, session_id));
    let refusal = report
        .verdicts
        .iter()
        .find(|verdict| verdict.decision == HookDecision::Deny)
        .map(|verdict| Refusal::Hook {
            hook_id: verdict.hook_id.clone(),
            reason: verdict.reason.clone(),
        });
    AnswerReview {
        intent,
        refusal,
        paths,
        hooks: Some(report),
    }
}

fn now_micros() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i64
}

/// One entry in the approval audit trail.
///
/// Recorded for every `review_answer` call, whether the answer was accepted or
/// refused. The audit log is a sidecar: it never intervenes, only observes.
/// The host reads it via [`drain_audit_log`] to persist or display it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub timestamp_us: i64,
    pub session_id: Option<String>,
    pub request_id: String,
    pub intent: ApprovalIntent,
    pub accepted: bool,
    pub refusal: Option<String>,
}

static AUDIT_LOG: std::sync::LazyLock<std::sync::Mutex<Vec<AuditEntry>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

/// How many audit entries are kept before old ones are evicted.
const AUDIT_LOG_CAPACITY: usize = 1024;

fn record_audit(entry: AuditEntry) {
    let mut log = match AUDIT_LOG.lock() {
        Ok(log) => log,
        Err(_) => return,
    };
    log.push(entry);
    while log.len() > AUDIT_LOG_CAPACITY {
        log.remove(0);
    }
}

/// Take all accumulated audit entries, clearing the log.
pub fn drain_audit_log() -> Vec<AuditEntry> {
    let mut log = match AUDIT_LOG.lock() {
        Ok(log) => log,
        Err(_) => return Vec::new(),
    };
    std::mem::take(&mut *log)
}

/// Read the audit log without clearing it.
pub fn read_audit_log() -> Vec<AuditEntry> {
    let log = match AUDIT_LOG.lock() {
        Ok(log) => log,
        Err(_) => return Vec::new(),
    };
    log.clone()
}

#[path = "approval/decide.rs"]
pub mod decide;

#[cfg(test)]
mod test_support;

#[cfg(test)]
#[path = "approval/tests.rs"]
mod tests;
