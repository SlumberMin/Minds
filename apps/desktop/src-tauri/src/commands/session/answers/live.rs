//! Opt-in contract probe against a local deterministic provider. It issues a
//! single write request; this test only ever **denies** the synthetic action.
use super::*;
use minds_intelligence_policy::PolicyResolver;
use minds_runtime::{
    RuntimeAdapter, ShutdownMode,
    domain::{HostCommand, RuntimeEvent, UiRequest},
};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires isolated OMP home, fake local provider and MINDS_SMOKE_OMP"]
fn runtime_denial_round_trip() {
    let path = std::env::var_os("MINDS_SMOKE_OMP").expect("explicit smoke executable");
    let dir = std::env::temp_dir().join(format!("minds-roundtrip-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    if std::env::var_os("MINDS_SMOKE_PROJECT").is_some() {
        std::fs::write(
            dir.join("AGENTS.md"),
            "Follow fixture rule MINDS_PROJECT_RULE.",
        )
        .unwrap();
    }
    let resolver = PolicyResolver::embedded();
    let template = dir.join("minds.md");
    std::fs::write(&template, OmpAdapter::MINDS_TEMPLATE).unwrap();
    let use_minds = std::env::var_os("MINDS_SMOKE_BASELINE").is_none();
    let launch = OmpLaunch {
        approval_mode: ApprovalMode::AlwaysAsk,
        executable: path.into(),
        cwd: Some(dir.clone()),
        provider: Some("offline-local".into()),
        model: Some("local-placeholder".into()),
        session_id: None,
        extra_args: vec![],
        replay_history: false,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: use_minds.then(|| {
            format!(
                "{}\n{}",
                resolver.stable_prefix(),
                crate::commands::personality::PersonalitySaveArgs::default().render()
            )
        }),
    };
    let mut runtime =
        OmpAdapter::start_with_template(launch, None, use_minds.then_some(template)).unwrap();
    let events = runtime.take_events().unwrap();
    let pending = PendingApprovals::new();
    let deadline = Instant::now() + Duration::from_secs(35);
    let mut started = None;
    let mut submitted = false;
    let mut complete = false;
    let mut denied = 0;
    let raw = "实现离线检查 MINDS_ROUNDTRIP";
    while let Ok(event) = events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        pending.record("probe", &event);
        match event {
            RuntimeEvent::Bound { .. } if !submitted => {
                submitted = true;
                let text = if use_minds {
                    resolver.prepare(raw, "", "", None)
                } else {
                    raw.into()
                };
                runtime
                    .submit(HostCommand::Prompt {
                        text,
                        images: vec![],
                    })
                    .unwrap();
            }
            RuntimeEvent::UiRequested {
                request:
                    UiRequest::Approval {
                        request_id,
                        choices,
                        ..
                    },
            } => {
                let value = choices
                    .iter()
                    .find(|c| c.intent == ApprovalIntent::Deny)
                    .unwrap()
                    .id
                    .clone();
                let answer = UiAnswer::Choice { request_id, value };
                route(
                    &pending,
                    "probe",
                    &answer,
                    &ApprovalPolicy::default(),
                    &MatchOptions::for_home(String::new()),
                    |_| panic!("denial must never snapshot"),
                    |dest| {
                        assert_eq!(dest, Destination::Runtime);
                        runtime
                            .submit(HostCommand::AnswerUi {
                                answer: answer.clone(),
                            })
                            .map_err(|e| RpcError::from(e.to_string()))
                    },
                )
                .unwrap();
                denied += 1;
            }
            RuntimeEvent::TurnStarted { turn_id } => {
                started = Some(turn_id);
            }
            RuntimeEvent::TurnYielded {
                status, turn_id, ..
            } => {
                assert_eq!(started.as_ref(), Some(&turn_id));
                complete = status == minds_runtime::domain::TurnStatus::Completed;
                eprintln!("turn status: {status:?}");
                if complete || denied == 0 {
                    break;
                }
            }
            RuntimeEvent::Notice { notice } => {
                assert_ne!(
                    notice.code.as_deref(),
                    Some("omp.host-tools"),
                    "{}",
                    notice.message
                );
            }
            RuntimeEvent::Stopped { .. } => break,
            _ => {}
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    let _ = runtime.shutdown(ShutdownMode::Force);
    assert!(!dir.join("probe.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(denied, 1);
    assert!(complete);
}
