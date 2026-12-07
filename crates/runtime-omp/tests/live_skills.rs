//! End-to-end skill discovery against a real `omp` binary.
//!
//! Ignored by default: CI has no OMP install. Run with
//! `cargo test -p minds-runtime-omp --test live_skills -- --ignored --nocapture`.
//!
//! This catches the failure a fixture cannot: the CLI changing its result
//! shape while our parser keeps passing hand-written JSON.

use std::path::Path;

use minds_runtime_omp::skills;

fn runtime_path() -> Option<std::path::PathBuf> {
    minds_runtime::locate().map(|info| info.path)
}

#[test]
#[ignore = "needs an installed OMP"]
fn discovers_real_skills_and_reports_warnings() {
    let Some(executable) = runtime_path() else {
        eprintln!("skipping: no omp installed");
        return;
    };
    let cwd = Path::new(".");

    let snapshot =
        skills::snapshot(&executable, cwd, Vec::new()).expect("real omp skill list parses");
    eprintln!(
        "discovered {} skills, {} warnings",
        snapshot.skills.len(),
        snapshot.warnings.len()
    );
    // Every discovered skill must carry the fields the UI renders; a shape
    // change that empties them would otherwise look like a healthy empty page.
    for skill in &snapshot.skills {
        assert!(!skill.name.is_empty(), "nameless skill leaked through");
        assert!(
            !skill.file_path.is_empty(),
            "{}: missing file path",
            skill.name
        );
        assert!(!skill.source.is_empty(), "{}: missing source", skill.name);
    }
}
