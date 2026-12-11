//! What a user sees when the runtime cannot start.
//!
//! Ignored: it manipulates the real config directory, so it must not run in CI.
//! Run locally with
//! `cargo test -p minds-runtime-omp --test live_no_provider -- --ignored --nocapture`.

use std::time::Duration;

use minds_runtime::adapter::RuntimeAdapter;
use minds_runtime::domain::RuntimeEvent;
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};

#[test]
#[ignore = "needs an installed OMP and temporarily moves its config"]
fn a_missing_provider_is_reported_with_an_actionable_message() {
    let Some(info) = minds_runtime::locate() else {
        eprintln!("skipping: no omp installed");
        return;
    };
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let agent_dir = std::path::PathBuf::from(home).join(".omp").join("agent");
    let models = ["models.yml", "models.json"]
        .iter()
        .map(|name| agent_dir.join(name))
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    if models.is_empty() {
        eprintln!("skipping: no models config to move");
        return;
    }

    // Move the provider config aside, then put it back no matter what.
    let moved: Vec<(std::path::PathBuf, std::path::PathBuf)> = models
        .iter()
        .map(|path| (path.clone(), path.with_extension("minds-test-bak")))
        .collect();
    for (from, to) in &moved {
        let _ = std::fs::rename(from, to);
    }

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
    let mut adapter = OmpAdapter::start(launch, None).expect("adapter constructs");
    let events = adapter.take_events().expect("event stream");

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut notice = None;
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(500)) {
            Ok(RuntimeEvent::Notice { notice: found })
                if found.code.as_deref() == Some("omp.startup") =>
            {
                notice = Some(found);
                break;
            }
            Ok(RuntimeEvent::Stopped { .. }) => break,
            Ok(other) => eprintln!("other: {other:?}"),
            Err(error) => eprintln!("recv: {error:?}"),
        }
    }

    for (from, to) in &moved {
        let _ = std::fs::rename(to, from);
    }

    let notice = notice.expect("a startup failure must produce an omp.startup notice");
    eprintln!("notice: {}", notice.message);
    assert!(
        notice.message.contains("Provider"),
        "the message must name the problem: {}",
        notice.message
    );
    assert!(
        notice.message.contains("omp setup") || notice.message.contains("models.yml"),
        "the message must say what to do: {}",
        notice.message
    );
}
