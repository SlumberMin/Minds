//! Opening an existing session must replay its transcript.
//!
//! Ignored: it needs a real OMP with at least one saved session.

use std::time::Duration;

use minds_runtime::adapter::RuntimeAdapter;
use minds_runtime::domain::{MessageRole, RuntimeEvent};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};

#[test]
#[ignore = "needs an installed OMP with a saved session"]
fn reopening_a_session_replays_its_messages() {
    let Some(root) = minds_runtime_omp::default_sessions_root() else {
        eprintln!("skipping: no home directory");
        return;
    };
    let mut index = minds_runtime_omp::SessionIndex::new();
    let report = index.refresh(&root);
    let Some(session) = report.sessions.first() else {
        eprintln!("skipping: no saved sessions");
        return;
    };
    let Some(info) = minds_runtime::locate() else {
        eprintln!("skipping: no omp installed");
        return;
    };
    eprintln!("reopening {} ({:?})", session.id, session.cwd);

    let launch = OmpLaunch {
        approval_mode: ApprovalMode::AlwaysAsk,
        executable: info.path,
        cwd: Some(std::path::PathBuf::from(&session.cwd)),
        provider: None,
        model: None,
        session_id: Some(session.id.clone()),
        extra_args: Vec::new(),
        replay_history: true,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    let mut adapter = OmpAdapter::start(launch, None).expect("adapter starts");
    let events = adapter.take_events().expect("event stream");

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut user_messages = 0;
    let mut assistant_messages = 0;
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(300)) {
            Ok(RuntimeEvent::MessageUpdated { role, patch, .. }) => {
                if patch
                    .replace_text
                    .as_deref()
                    .is_some_and(|text| !text.trim().is_empty())
                {
                    match role {
                        MessageRole::User => user_messages += 1,
                        MessageRole::Assistant => assistant_messages += 1,
                        MessageRole::System => {}
                    }
                }
            }
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if user_messages > 0 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = adapter.shutdown(minds_runtime::adapter::ShutdownMode::Graceful);

    eprintln!("replayed {user_messages} user / {assistant_messages} assistant messages");
    assert!(
        user_messages > 0,
        "reopening a session must replay at least one user message"
    );
}
