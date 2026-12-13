//! Explicitly opt-in RPC startup probe. No prompt, model request or user
//! directory mutation is necessary. Run using a fresh isolated agent home.
use minds_runtime::{
    RuntimeAdapter, ShutdownMode,
    domain::{RuntimeEvent, RuntimeQuery, RuntimeQueryResult},
};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires an isolated home and MINDS_SMOKE_OMP executable"]
fn binds_compact_template_without_a_model_request() {
    let executable =
        PathBuf::from(std::env::var_os("MINDS_SMOKE_OMP").expect("set test executable"));
    let dir = std::env::temp_dir().join(format!("minds-omp-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("private cwd");
    let path = dir.join("minds.md");
    std::fs::write(&path, OmpAdapter::MINDS_TEMPLATE).expect("write template");
    let launch = OmpLaunch {
        approval_mode: ApprovalMode::AlwaysAsk,
        executable,
        cwd: Some(dir.clone()),
        provider: None,
        model: None,
        session_id: None,
        extra_args: vec![],
        replay_history: false,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: Some("Minds · RPC startup check".into()),
    };
    let mut adapter = OmpAdapter::start_with_template(launch, None, Some(path)).expect("launch");
    let events = adapter.take_events().expect("stream");
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut bound = false;
    while let Ok(event) = events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        match event {
            RuntimeEvent::Bound { .. } => {
                bound = true;
                break;
            }
            RuntimeEvent::Stopped { .. } => break,
            RuntimeEvent::Notice { notice } => {
                eprintln!("notice: {}", notice.message);
                if notice.code.as_deref() == Some("omp.host-tools") {
                    break;
                }
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    let ready = bound
        && matches!(
            adapter.query(RuntimeQuery::SessionStats),
            Ok(RuntimeQueryResult::Stats(_))
        );
    let _ = adapter.shutdown(ShutdownMode::Force);
    let _ = std::fs::remove_dir_all(dir);
    assert!(ready, "expected a bound session and decoded session stats");
}
