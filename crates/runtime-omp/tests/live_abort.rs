//! Aborting a running turn against the real runtime.
//!
//! Ignored: needs an installed OMP with a provider.

use std::time::Duration;

use minds_runtime::adapter::{RuntimeAdapter, ShutdownMode};
use minds_runtime::domain::{HostCommand, RuntimeEvent, TurnStatus};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};

#[test]
#[ignore = "needs an installed OMP with a configured provider"]
fn aborting_a_running_turn_yields_aborted() {
    let Some(info) = minds_runtime::locate() else {
        eprintln!("skipping: no omp installed");
        return;
    };
    let launch = OmpLaunch {
        approval_mode: ApprovalMode::AlwaysAsk,
        executable: info.path,
        cwd: None,
        provider: None,
        model: None,
        session_id: None,
        extra_args: Vec::new(),
        replay_history: true,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    let mut adapter = OmpAdapter::start(launch, None).expect("adapter starts");
    let events = adapter.take_events().expect("event stream");

    // A prompt that takes long enough to abort mid-flight.
    adapter
        .submit(HostCommand::Prompt {
            text: "Count from 1 to 200, one number per line.".into(),
            images: vec![],
        })
        .expect("prompt accepted");

    // Wait until text starts streaming, then abort.
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let mut saw_text = false;
    while std::time::Instant::now() < deadline && !saw_text {
        match events.recv_timeout(Duration::from_millis(300)) {
            Ok(RuntimeEvent::MessageUpdated { patch, .. }) if patch.append_text.is_some() => {
                saw_text = true;
            }
            Ok(RuntimeEvent::Stopped { .. }) => break,
            Ok(_) | Err(_) => {}
        }
    }
    assert!(
        saw_text,
        "the turn must start streaming before it can be aborted"
    );

    adapter.submit(HostCommand::Abort).expect("abort accepted");

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut status = None;
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(300)) {
            Ok(RuntimeEvent::TurnYielded { status: found, .. }) => {
                status = Some(found);
                break;
            }
            Ok(RuntimeEvent::Stopped { .. }) => break,
            Ok(_) | Err(_) => {}
        }
    }
    let _ = adapter.shutdown(ShutdownMode::Graceful);

    eprintln!("turn status after abort: {status:?}");
    assert_eq!(
        status,
        Some(TurnStatus::Aborted),
        "an aborted turn must report Aborted, not Completed"
    );
}
