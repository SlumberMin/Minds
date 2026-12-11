//! Host approval cards for tool calls the gateway's rules mark `Ask` (S4).
//!
//! The HostTool callback is synchronous, so it cannot be suspended: the
//! callback thread blocks here until the user answers the card or the timeout
//! passes, which counts as a denial. The card is the same `Approval` request
//! the runtime's own approvals use, injected into the session's event stream,
//! so the answer goes through the same host review (path rules, hooks) before
//! it is resolved here instead of being forwarded to the runtime.

use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use minds_runtime::domain::{
    ApprovalChoice, ApprovalIntent, Confidence, PathAccess, PathAccessKind, RuntimeEvent, UiAnswer,
    UiRequest,
};
use minds_tool_system::{ApprovalAnswer, ApprovalAsk, ToolApprover};

use crate::session::SessionManager;

/// Request ids of cards this module owns; never forwarded to a runtime.
pub const REQUEST_PREFIX: &str = "mts-approval-";

#[derive(Clone, Default)]
pub struct HostToolApprover {
    sessions: Option<SessionManager>,
    waiting: Arc<Mutex<HashMap<String, Sender<ApprovalAnswer>>>>,
}

impl HostToolApprover {
    pub fn new(sessions: SessionManager) -> Self {
        Self {
            sessions: Some(sessions),
            waiting: Arc::default(),
        }
    }

    pub fn owns(request_id: &str) -> bool {
        request_id.starts_with(REQUEST_PREFIX)
    }

    /// Deliver the user's (already reviewed) answer to the waiting call.
    pub fn resolve(&self, answer: &UiAnswer) -> bool {
        let Some(tx) = self
            .waiting
            .lock()
            .ok()
            .and_then(|mut w| w.remove(answer.request_id()))
        else {
            return false;
        };
        let verdict = match answer {
            UiAnswer::Choice { value, .. } if value == "approve" => ApprovalAnswer::Approved,
            _ => ApprovalAnswer::Denied {
                reason: "the user declined".into(),
            },
        };
        tx.send(verdict).is_ok()
    }

    fn target_session(&self, wanted: &str) -> Option<String> {
        let open = self.sessions.as_ref()?.open_sessions();
        if open.iter().any(|id| id == wanted) {
            return Some(wanted.to_owned());
        }
        // The runtime may report an id the host did not open it under; with a
        // single open session there is no doubt which card stream it belongs to.
        (open.len() == 1).then(|| open[0].clone())
    }
}

pub fn card(request_id: &str, ask: &ApprovalAsk) -> UiRequest {
    UiRequest::Approval {
        request_id: request_id.to_owned(),
        title: format!("允许工具：{}（{}）", ask.tool_name, ask.reason),
        tool: ask.tool_id.clone(),
        call_id: None,
        choices: vec![
            ApprovalChoice {
                id: "approve".into(),
                label: "允许".into(),
                intent: ApprovalIntent::Approve,
            },
            ApprovalChoice {
                id: "deny".into(),
                label: "拒绝".into(),
                intent: ApprovalIntent::Deny,
            },
        ],
        paths: ask
            .paths
            .iter()
            .map(|(path, write)| PathAccess {
                path: path.clone(),
                access: if *write {
                    PathAccessKind::Write
                } else {
                    PathAccessKind::Read
                },
            })
            .collect(),
        confidence: Confidence::Exact,
    }
}

impl ToolApprover for HostToolApprover {
    fn ask(&self, ask: &ApprovalAsk, timeout: Duration) -> ApprovalAnswer {
        let Some(session) = self.target_session(&ask.session_id) else {
            return ApprovalAnswer::Denied {
                reason: "no open session to show the approval card in".into(),
            };
        };
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let request_id = format!("{REQUEST_PREFIX}{}-{serial}", std::process::id());
        let (tx, rx) = channel();
        if let Ok(mut waiting) = self.waiting.lock() {
            waiting.insert(request_id.clone(), tx);
        }
        let event = RuntimeEvent::UiRequested {
            request: card(&request_id, ask),
        };
        let injected = self
            .sessions
            .as_ref()
            .is_some_and(|s| s.inject(&session, event).is_ok());
        let answer = if injected {
            rx.recv_timeout(timeout).unwrap_or(ApprovalAnswer::TimedOut)
        } else {
            ApprovalAnswer::Denied {
                reason: "the approval card could not be shown".into(),
            }
        };
        if let Ok(mut waiting) = self.waiting.lock() {
            waiting.remove(&request_id);
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> ApprovalAsk {
        ApprovalAsk {
            session_id: "s".into(),
            tool_id: "t".into(),
            tool_name: "T".into(),
            reason: "r".into(),
            paths: vec![("C:/a".into(), true)],
        }
    }

    #[test]
    fn without_a_session_the_ask_is_denied_at_once() {
        let approver = HostToolApprover::default();
        assert!(matches!(
            approver.ask(&ask(), Duration::from_millis(10)),
            ApprovalAnswer::Denied { .. }
        ));
    }

    #[test]
    fn a_resolved_answer_reaches_the_waiting_call() {
        let approver = HostToolApprover::default();
        let (tx, rx) = channel();
        approver
            .waiting
            .lock()
            .unwrap()
            .insert(format!("{REQUEST_PREFIX}1"), tx);
        assert!(approver.resolve(&UiAnswer::Choice {
            request_id: format!("{REQUEST_PREFIX}1"),
            value: "approve".into(),
        }));
        assert_eq!(rx.recv().unwrap(), ApprovalAnswer::Approved);
        assert!(!approver.resolve(&UiAnswer::Cancel {
            request_id: format!("{REQUEST_PREFIX}1"),
        }));
    }

    #[test]
    fn the_card_names_paths_and_both_choices() {
        let UiRequest::Approval { choices, paths, .. } = card("x", &ask()) else {
            panic!("approval");
        };
        assert_eq!(choices.len(), 2);
        assert_eq!(paths[0].access, PathAccessKind::Write);
    }
}
