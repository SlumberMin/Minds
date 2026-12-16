//! Run via scripts/measure-prompt.py --sessions with an isolated loopback provider.
use super::*;
use minds_runtime::domain::{MessageRole, TurnStatus};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};

fn launch(id: &str) -> AdapterFactory {
    let launch = OmpLaunch {
        executable: std::env::var_os("MINDS_SMOKE_OMP")
            .expect("explicit fixture")
            .into(),
        provider: Some("offline-local".into()),
        model: Some("local-placeholder".into()),
        session_id: Some(id.into()),
        cwd: Some(
            std::env::var_os("OMP_CONFIG_DIR")
                .expect("isolated config")
                .into(),
        ),
        approval_mode: ApprovalMode::AlwaysAsk,
        extra_args: vec![],
        replay_history: false,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    Arc::new(move || Ok(Box::new(OmpAdapter::start(launch.clone(), None).unwrap())))
}

fn close(manager: &SessionManager, id: &str) {
    manager
        .begin_close(id, Default::default(), Default::default())
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
}

fn until(rx: &std::sync::mpsc::Receiver<EventBatch>, done: impl Fn(&RuntimeEvent) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(25);
    loop {
        let batch = rx
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .expect("timed out waiting for engine");
        for event in batch.events {
            assert!(
                !matches!(
                    event,
                    RuntimeEvent::Stopped { .. } | RuntimeEvent::UiRequested { .. }
                ),
                "unexpected stop or tool"
            );
            if done(&event) {
                return;
            }
        }
    }
}

#[test]
#[ignore = "requires isolated OMP home and two simultaneous loopback requests"]
fn two_engines_run_in_parallel_and_twenty_reopens_release_their_slots() {
    let manager = SessionManager::new();
    let open = |id: &str| {
        let (tx, rx) = channel();
        manager
            .open(
                id.into(),
                launch(id),
                Arc::new(move |batch| {
                    let _ = tx.send(batch);
                }),
                PumpConfig::default(),
            )
            .unwrap();
        rx
    };
    let a = uuid::Uuid::new_v4().to_string();
    let b = uuid::Uuid::new_v4().to_string();
    let first = open(&a);
    let second = open(&b);
    for (id, rx, marker) in [(&a, &first, "MINDS_LEFT"), (&b, &second, "MINDS_RIGHT")] {
        until(
            rx,
            |e| matches!(e,RuntimeEvent::Bound{session} if &session.session_id==id),
        );
        manager
            .submit(
                id,
                HostCommand::Prompt {
                    text: marker.into(),
                    images: vec![],
                },
            )
            .unwrap();
    }
    for (id, rx, expected, other) in [
        (&a, &first, "MINDS_LEFT", "MINDS_RIGHT"),
        (&b, &second, "MINDS_RIGHT", "MINDS_LEFT"),
    ] {
        let result = std::cell::RefCell::new(String::new());
        until(rx, |event| match event {
            RuntimeEvent::MessageUpdated {
                role: MessageRole::Assistant,
                patch,
                ..
            } => {
                if let Some(text) = &patch.replace_text {
                    *result.borrow_mut() = text.clone();
                }
                if let Some(text) = &patch.append_text {
                    result.borrow_mut().push_str(text);
                }
                false
            }
            RuntimeEvent::TurnYielded { status, .. } => {
                assert_eq!(*status, TurnStatus::Completed);
                true
            }
            _ => false,
        });
        assert!(result.borrow().contains(expected) && !result.borrow().contains(other));
        close(&manager, id);
    }
    assert!(manager.open_sessions().is_empty());
    for _ in 0..20 {
        let rx = open(&a);
        until(
            &rx,
            |e| matches!(e,RuntimeEvent::Bound{session} if session.session_id==a),
        );
        close(&manager, &a);
        assert!(manager.open_sessions().is_empty());
        assert!(manager.inner.lock().unwrap().slots.owner(&a).is_none());
    }
}
