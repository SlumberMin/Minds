use super::RpcError;
use crate::approval::PendingApprovals;
use minds_runtime::{
    approval::{ApprovalPolicy, MatchOptions, PendingApproval, review_answer},
    domain::{ApprovalIntent, UiAnswer},
};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Runtime,
    Tool,
    Memory,
}

pub(super) fn unknown() -> RpcError {
    RpcError {
        code: "approval-denied".into(),
        message: "请求已处理、正在提交或不存在。".into(),
    }
}

/// Review exactly the host-held ticket, then route once to its owner. The
/// runtime branch includes reviewed approvals *and* normal questions.
pub(super) fn route(
    pending: &PendingApprovals,
    session: &str,
    answer: &UiAnswer,
    policy: &ApprovalPolicy,
    options: &MatchOptions,
    before_write: impl FnOnce(&PendingApproval),
    deliver: impl FnOnce(Destination) -> Result<(), RpcError>,
) -> Result<(), RpcError> {
    let id = answer.request_id();
    pending
        .dispatch(session, id, |approval| {
            if let Some(request) = approval {
                let review = review_answer(policy, request, answer, options, Some(session));
                if let Some(refusal) = review.refusal {
                    return Err(RpcError {
                        code: "approval-denied".into(),
                        message: crate::approval::refusal_message(&refusal),
                    });
                }
                if review.intent == ApprovalIntent::Approve {
                    before_write(request);
                }
            }
            let destination = if crate::tool_approval::HostToolApprover::owns(id) {
                if approval.is_none() {
                    return Err(unknown());
                }
                Destination::Tool
            } else if crate::memory_approval::MemoryApprovals::owns(id) {
                if approval.is_some() {
                    return Err(unknown());
                }
                Destination::Memory
            } else {
                Destination::Runtime
            };
            deliver(destination)
        })
        .unwrap_or_else(|| Err(unknown()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime::domain::{ApprovalChoice, Confidence, RuntimeEvent, UiRequest};
    fn record(p: &PendingApprovals, id: &str) {
        p.record(
            "s",
            &RuntimeEvent::UiRequested {
                request: UiRequest::Approval {
                    request_id: id.into(),
                    title: "Allow tool: shell".into(),
                    tool: "shell".into(),
                    call_id: None,
                    choices: vec![
                        ApprovalChoice {
                            id: "yes".into(),
                            label: "Allow once".into(),
                            intent: ApprovalIntent::Approve,
                        },
                        ApprovalChoice {
                            id: "no".into(),
                            label: "Deny".into(),
                            intent: ApprovalIntent::Deny,
                        },
                    ],
                    paths: vec![],
                    confidence: Confidence::Exact,
                },
            },
        );
    }
    fn send(
        p: &PendingApprovals,
        answer: &UiAnswer,
        deliver: impl FnOnce(Destination) -> Result<(), RpcError>,
    ) -> Result<(), RpcError> {
        route(
            p,
            "s",
            answer,
            &ApprovalPolicy::default(),
            &MatchOptions::for_home(String::new()),
            |_| {},
            deliver,
        )
    }
    #[test]
    fn approval_deny_cancel_delivered_once_after_review() {
        for answer in [
            UiAnswer::Choice {
                request_id: "r".into(),
                value: "yes".into(),
            },
            UiAnswer::Choice {
                request_id: "r".into(),
                value: "no".into(),
            },
            UiAnswer::Cancel {
                request_id: "r".into(),
            },
        ] {
            let p = PendingApprovals::new();
            record(&p, "r");
            assert!(send(&p, &answer, |_| Err(unknown())).is_err());
            assert!(p.get("s", "r").is_some());
            let mut sent = 0;
            send(&p, &answer, |dest| {
                assert_eq!(dest, Destination::Runtime);
                assert!(send(&p, &answer, |_| panic!("concurrent replay")).is_err());
                sent += 1;
                Ok(())
            })
            .expect("submit");
            assert_eq!(sent, 1);
            assert!(send(&p, &answer, |_| panic!("duplicate")).is_err());
        }
    }
    #[test]
    fn host_and_regular_requests_are_dispatched_only_to_their_owner() {
        let p = PendingApprovals::new();
        let tool = format!("{}1", crate::tool_approval::REQUEST_PREFIX);
        record(&p, &tool);
        send(
            &p,
            &UiAnswer::Choice {
                request_id: tool,
                value: "no".into(),
            },
            |dest| {
                assert_eq!(dest, Destination::Tool);
                Ok(())
            },
        )
        .unwrap();
        for (id, owner) in [
            ("question".to_owned(), Destination::Runtime),
            (
                format!("{}1", crate::memory_approval::REQUEST_PREFIX),
                Destination::Memory,
            ),
        ] {
            p.record(
                "s",
                &RuntimeEvent::UiRequested {
                    request: UiRequest::Confirm {
                        request_id: id.clone(),
                        title: "Confirm".into(),
                        message: None,
                        timeout_ms: None,
                    },
                },
            );
            let answer = UiAnswer::Confirm {
                request_id: id,
                value: false,
            };
            send(&p, &answer, |dest| {
                assert_eq!(dest, owner);
                Ok(())
            })
            .unwrap();
            assert!(send(&p, &answer, |_| panic!("duplicate")).is_err());
        }
    }
    #[test]
    fn invalid_choice_does_not_consume_or_dispatch() {
        let p = PendingApprovals::new();
        record(&p, "k");
        let a = UiAnswer::Choice {
            request_id: "k".into(),
            value: "not listed".into(),
        };
        assert!(send(&p, &a, |_| panic!("unreviewed")).is_err());
        assert!(p.get("s", "k").is_some());
    }
}

#[cfg(test)]
mod live;
