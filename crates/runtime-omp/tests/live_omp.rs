//! End-to-end against a real `omp` binary.
//!
//! Ignored by default: it needs OMP installed and a configured provider, which
//! CI does not have. Run with
//! `cargo test -p minds-runtime-omp --test live_omp -- --ignored --nocapture`.
//!
//! This is the test that would catch an adapter that only works against
//! recorded frames — a fabricated JSONL can be internally consistent while the
//! real process behaves differently.

use std::time::Duration;

use minds_runtime::adapter::{RuntimeAdapter, ShutdownMode};
use minds_runtime::domain::{HostCommand, RuntimeEvent, UiRequest};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};

/// The runtime must be found; the test is skipped (not failed) when it is not.
fn runtime_path() -> Option<std::path::PathBuf> {
    minds_runtime::locate().map(|info| info.path)
}

#[test]
#[ignore = "needs an installed OMP with a configured provider"]
fn a_real_prompt_streams_text() {
    let Some(executable) = runtime_path() else {
        eprintln!("skipping: no omp installed");
        return;
    };

    let launch = OmpLaunch {
        approval_mode: ApprovalMode::AlwaysAsk,
        executable,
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
    let mut adapter = OmpAdapter::start(launch, None).expect("adapter starts against a real omp");
    let events = adapter.take_events().expect("event stream");

    adapter
        .submit(HostCommand::Prompt {
            text: "Reply with exactly: MINDS".into(),
            images: vec![],
        })
        .expect("prompt accepted");

    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    let mut text = String::new();
    let mut saw_yield = false;
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(500)) {
            Ok(RuntimeEvent::MessageUpdated { patch, .. }) => {
                if let Some(append) = patch.append_text {
                    text.push_str(&append);
                }
                if let Some(replace) = patch.replace_text {
                    text = replace;
                }
            }
            Ok(RuntimeEvent::TurnYielded { .. }) => {
                saw_yield = true;
                break;
            }
            Ok(RuntimeEvent::Stopped { .. }) => break,
            Ok(RuntimeEvent::Notice { notice }) => {
                eprintln!("notice: {} {}", notice.level as u8, notice.message);
            }
            Ok(_) => {}
            Err(_) => {}
        }
    }

    let _ = adapter.shutdown(ShutdownMode::Graceful);
    assert!(saw_yield, "the turn must yield; collected text: {text:?}");
    assert!(!text.trim().is_empty(), "the assistant must produce text");
    eprintln!("assistant said: {text:?}");
}

#[test]
#[ignore = "needs an installed OMP with a configured provider"]
fn a_real_write_tool_triggers_an_approval() {
    let Some(executable) = runtime_path() else {
        eprintln!("skipping: no omp installed");
        return;
    };

    let dir = std::env::temp_dir().join(format!("minds-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");

    let launch = OmpLaunch {
        approval_mode: ApprovalMode::AlwaysAsk,
        executable,
        cwd: Some(dir.clone()),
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

    adapter
        .submit(HostCommand::Prompt {
            text: "Use the write tool to create approval-probe.txt containing OK.".into(),
            images: vec![],
        })
        .expect("prompt accepted");

    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    let mut approval = None;
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(500)) {
            Ok(RuntimeEvent::UiRequested {
                request: request @ UiRequest::Approval { .. },
            }) => {
                approval = Some(request);
                break;
            }
            Ok(RuntimeEvent::TurnYielded { .. }) | Ok(RuntimeEvent::Stopped { .. }) => break,
            Ok(_) | Err(_) => {}
        }
    }

    let _ = adapter.shutdown(ShutdownMode::Graceful);
    let request = approval.expect("a write tool must raise an approval under always-ask");
    let UiRequest::Approval {
        tool,
        confidence,
        choices,
        ..
    } = &request
    else {
        unreachable!()
    };
    eprintln!("approval: tool={tool} confidence={confidence:?} choices={choices:?}");
    assert!(!tool.is_empty());
    assert!(!choices.is_empty(), "the runtime must offer choices");
    let _ = std::fs::remove_dir_all(&dir);
}
