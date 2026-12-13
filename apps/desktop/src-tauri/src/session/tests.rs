use super::*;
use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};

fn script() -> EventScript {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../packages/runtime-contract/fixtures/demo-conversation.json");
    let raw = std::fs::read_to_string(path).expect("fixture readable");
    serde_json::from_str(&raw).expect("fixture parses")
}

/// A factory that rebuilds the same synthetic script on every call.
fn synthetic_factory() -> AdapterFactory {
    Arc::new(|| {
        Ok(Box::new(SyntheticAdapter::new(script(), Clock::Instant)) as Box<dyn RuntimeAdapter>)
    })
}

fn collector() -> (BatchSink, Arc<Mutex<Vec<EventBatch>>>) {
    let batches = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&batches);
    let sink: BatchSink = Arc::new(move |batch| {
        store.lock().expect("batch store").push(batch);
    });
    (sink, batches)
}

fn wait_for_batches(batches: &Arc<Mutex<Vec<EventBatch>>>, minimum: usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if batches.lock().expect("batches").len() >= minimum {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "timed out waiting for {minimum} batches, saw {}",
        batches.lock().expect("batches").len()
    );
}

/// Wait until some batch contains an event satisfying `predicate`.
fn wait_for_event(
    batches: &Arc<Mutex<Vec<EventBatch>>>,
    predicate: impl Fn(&RuntimeEvent) -> bool,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        let seen = batches
            .lock()
            .expect("batches")
            .iter()
            .flat_map(|batch| batch.events.iter().cloned())
            .any(|event| predicate(&event));
        if seen {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for the expected event");
}

#[test]
fn opening_the_same_session_twice_is_rejected() {
    let manager = SessionManager::new();
    let (sink, _) = collector();
    let config = PumpConfig::default();

    manager
        .open("s1".into(), synthetic_factory(), sink.clone(), config)
        .expect("first open");
    let second = manager.open("s1".into(), synthetic_factory(), sink, config);
    assert!(matches!(second, Err(SessionError::AlreadyOpen { .. })));
    manager.close("s1").expect("close");
}

#[test]
fn commands_reach_the_runtime_and_events_are_batched() {
    let manager = SessionManager::new();
    let (sink, batches) = collector();

    manager
        .open(
            "s1".into(),
            synthetic_factory(),
            sink,
            PumpConfig::default(),
        )
        .expect("open");

    manager
        .submit(
            "s1",
            HostCommand::Prompt {
                text: "go".into(),
                images: vec![],
            },
        )
        .expect("prompt");

    wait_for_batches(&batches, 1);
    wait_for_event(&batches, |event| {
        matches!(event, RuntimeEvent::TurnStarted { .. })
    });

    {
        let batches = batches.lock().expect("batches");
        assert_eq!(batches.first().map(|batch| batch.seq), Some(1));
    }
    manager.close("s1").expect("close");
}

#[test]
fn a_crashing_runtime_is_restarted_and_reported() {
    // crash-recovery.json ends with a `crash` fault, so the first event
    // stream disconnects. The supervisor must restart it and tell the user,
    // rather than the session silently dying.
    let crash_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../packages/runtime-contract/fixtures/crash-recovery.json");
    let raw = std::fs::read_to_string(crash_path).expect("fixture readable");
    let script: EventScript = serde_json::from_str(&raw).expect("fixture parses");

    let manager = SessionManager::new();
    let (batches, store) = collector();
    let factory: AdapterFactory = {
        let script = script.clone();
        Arc::new(move || {
            Ok(
                Box::new(SyntheticAdapter::new(script.clone(), Clock::Instant))
                    as Box<dyn RuntimeAdapter>,
            )
        })
    };

    manager
        .open("crashy".into(), factory, batches, PumpConfig::default())
        .expect("open");
    manager
        .submit(
            "crashy",
            HostCommand::Prompt {
                text: "go".into(),
                images: vec![],
            },
        )
        .expect("prompt");

    // The restart notice is the observable proof that the supervisor acted.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut saw_restart = false;
    while std::time::Instant::now() < deadline {
        let seen = store
            .lock()
            .expect("batches")
            .iter()
            .flat_map(|batch| batch.events.iter())
            .any(|event| {
                matches!(
                    event,
                    RuntimeEvent::Notice { notice }
                        if notice.code.as_deref() == Some("runtime.restart")
                )
            });
        if seen {
            saw_restart = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(saw_restart, "a crash must restart and report");
    manager.close("crashy").expect("close");
}

#[test]
fn submitting_to_an_unknown_session_fails() {
    let manager = SessionManager::new();
    assert_eq!(
        manager.submit("nope", HostCommand::Abort),
        Err(SessionError::UnknownSession)
    );
}

#[test]
fn closing_releases_the_session_for_reopen() {
    let manager = SessionManager::new();
    let (sink, _) = collector();
    manager
        .open(
            "s1".into(),
            synthetic_factory(),
            sink.clone(),
            PumpConfig::default(),
        )
        .expect("open");
    manager.close("s1").expect("close");

    // The worker thread releases the slot asynchronously.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let result = manager.open(
            "s1".into(),
            synthetic_factory(),
            sink.clone(),
            PumpConfig::default(),
        );
        match result {
            Ok(_) => {
                manager.close("s1").expect("close reopened");
                break;
            }
            Err(SessionError::AlreadyOpen { .. }) => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "slot was never released"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
}

mod record;

#[test]
fn approval_snapshot_tracks_the_bound_session_and_live_host_review() {
    use crate::approval::ApprovalPolicyState;
    use minds_runtime::approval::{MatchOptions, PolicyMode};
    let policy = ApprovalPolicyState::load(None);
    let manager = SessionManager::new();
    let open = |id: &str| {
        manager
            .open_with(
                id.into(),
                synthetic_factory(),
                None,
                Some(policy.bind(MatchOptions::for_home("/home/test"))),
                collector().0,
                PumpConfig::default(),
            )
            .unwrap();
    };
    let mode =
        |id| serde_json::to_value(manager.snapshot(id).unwrap()).unwrap()["approvalMode"].clone();
    open("old");
    assert_eq!(mode("old"), "ask-before-write");
    let mut next = policy.get();
    next.mode = PolicyMode::ReadOnly;
    policy.save(next.clone(), false).unwrap();
    assert_eq!(mode("old"), "read-only");
    next.mode = PolicyMode::Yolo;
    policy.save(next, false).unwrap();
    open("new");
    assert_eq!(mode("old"), "read-only");
    assert_eq!(mode("new"), "yolo");
    manager.close("old").unwrap();
    manager.close("new").unwrap();
}

#[test]
fn an_open_session_reports_its_binding_and_can_be_replayed() {
    let manager = SessionManager::new();
    let (sink, batches) = collector();
    manager
        .open(
            "s1".into(),
            synthetic_factory(),
            sink,
            PumpConfig::default(),
        )
        .expect("open");
    wait_for_event(&batches, |event| {
        matches!(event, RuntimeEvent::ModelChanged { .. })
    });

    let snapshot = manager.snapshot("s1").expect("the session is open");
    assert_eq!(snapshot.approval_mode, None);
    assert_eq!(snapshot.status, SessionStatus::Ready);
    assert_eq!(snapshot.cwd.as_deref(), Some("/projects/demo"));
    assert!(snapshot.cursor >= 1);
    assert!(snapshot.retained_from <= snapshot.cursor);

    let replay = manager.replay("s1", 0).expect("the session is open");
    assert!(replay.complete);
    assert!(!replay.batches.is_empty());
    manager.close("s1").expect("close");
}

#[test]
fn an_unknown_session_has_neither_state_nor_replay() {
    let manager = SessionManager::new();
    assert!(manager.snapshot("nope").is_none());
    assert!(manager.replay("nope", 0).is_none());
}

#[test]
fn a_closed_session_stops_reporting_state() {
    let manager = SessionManager::new();
    let (sink, _) = collector();
    manager
        .open(
            "s1".into(),
            synthetic_factory(),
            sink,
            PumpConfig::default(),
        )
        .expect("open");
    assert!(manager.snapshot("s1").is_some());
    manager.close("s1").expect("close");

    // The worker thread releases the slot asynchronously.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while manager.snapshot("s1").is_some() {
        assert!(
            std::time::Instant::now() < deadline,
            "the record outlived the session"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn separate_user_prompts_without_a_runtime_echo_are_not_a_monologue() {
    use minds_runtime::domain::TurnStatus;
    use minds_runtime_synthetic::{ExpectMatch, ScriptStep};
    let mut conversation = script();
    conversation.steps.clear();
    for turn in 1..=6 {
        conversation.steps.push(ScriptStep::Expect {
            matcher: ExpectMatch::Prompt {
                text_contains: None,
            },
        });
        conversation.steps.push(ScriptStep::Emit {
            event: RuntimeEvent::TurnStarted {
                turn_id: turn.to_string(),
            },
        });
        conversation.steps.push(ScriptStep::Emit {
            event: RuntimeEvent::TurnYielded {
                turn_id: turn.to_string(),
                status: TurnStatus::Completed,
                usage: None,
            },
        });
    }
    conversation.steps.push(ScriptStep::Expect {
        matcher: ExpectMatch::Abort,
    });
    let factory: AdapterFactory = Arc::new(move || {
        Ok(Box::new(SyntheticAdapter::new(
            conversation.clone(),
            Clock::Instant,
        )))
    });
    let manager = SessionManager::new();
    let (sink, batches) = collector();
    manager
        .open("questions".into(), factory, sink, PumpConfig::default())
        .expect("open");
    for turn in 1..=6 {
        manager
            .submit(
                "questions",
                HostCommand::Prompt {
                    text: format!("question {turn}"),
                    images: vec![],
                },
            )
            .expect("prompt");
        wait_for_event(
            &batches,
            |event| matches!(event, RuntimeEvent::TurnYielded { turn_id, .. } if *turn_id == turn.to_string()),
        );
    }
    manager.close("questions").expect("close");
    assert!(!batches.lock().expect("batches").iter().flat_map(|batch| &batch.events).any(|event| {
        matches!(event, RuntimeEvent::Notice { notice } if notice.code.as_deref() == Some("stuck.monologue"))
    }));
}
