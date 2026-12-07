//! End-to-end check that our bundled-agent list matches a real OMP binary.
//!
//! Ignored by default: CI has no OMP install. Run with
//! `cargo test -p minds-runtime-omp --test live_agents -- --ignored --nocapture`.
//!
//! Bundled agents have no `list` command — the only official way to see them
//! is `omp agents unpack`. If a future OMP adds or removes one, this probe
//! fails instead of letting the settings page quietly show a stale roster.

use std::collections::BTreeSet;
use std::path::Path;

use minds_runtime_omp::agents;

fn runtime_path() -> Option<std::path::PathBuf> {
    minds_runtime::locate().map(|info| info.path)
}

#[test]
#[ignore = "needs an installed OMP"]
fn bundled_roster_matches_real_unpack() {
    let Some(executable) = runtime_path() else {
        eprintln!("skipping: no omp installed");
        return;
    };

    let target = std::env::temp_dir().join(format!("minds_live_agents_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&target);
    std::fs::create_dir_all(&target).expect("create unpack dir");

    let output = std::process::Command::new(&executable)
        .args(["agents", "unpack", "--dir"])
        .arg(&target)
        .arg("--json")
        .env("CI", "1")
        .output()
        .expect("run omp agents unpack");
    let raw = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "unpack failed: {raw}");

    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("unpack emits JSON");
    let written = parsed
        .get("written")
        .and_then(serde_json::Value::as_array)
        .expect("written array");
    let actual: BTreeSet<String> = written
        .iter()
        .filter_map(|item| item.as_str())
        .filter_map(|path| Path::new(path).file_stem())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    let expected: BTreeSet<String> = agents::BUNDLED_AGENTS
        .iter()
        .map(|(name, _)| (*name).to_string())
        .collect();

    eprintln!(
        "OMP bundled agents: {:?}; Minds roster: {:?}",
        actual, expected
    );
    assert_eq!(
        actual, expected,
        "bundled roster drifted — update BUNDLED_AGENTS"
    );

    let _ = std::fs::remove_dir_all(&target);
}
