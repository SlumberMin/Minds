//! Reads the real session directory, when one exists.
//!
//! Ignored by default: CI has no OMP and therefore no sessions. Its value is
//! local — it proves the parser accepts the files the runtime actually writes,
//! which a synthetic fixture cannot guarantee.

use minds_runtime_omp::{SessionIndex, default_sessions_root};

#[test]
#[ignore = "needs a real ~/.omp/agent/sessions directory"]
fn the_real_session_directory_parses() {
    let Some(root) = default_sessions_root() else {
        eprintln!("skipping: no home directory");
        return;
    };
    if !root.is_dir() {
        eprintln!("skipping: {} does not exist", root.display());
        return;
    }

    let mut index = SessionIndex::new();
    let report = index.refresh(&root);
    eprintln!(
        "sessions={} re_read={} unchanged={} skipped={}",
        report.sessions.len(),
        report.re_read,
        report.unchanged,
        report.skipped
    );

    for session in report.sessions.iter().take(5) {
        eprintln!(
            "  {} | {} | {} | {} entries | {} malformed | title={:?}",
            session.id,
            session.timestamp,
            session.cwd,
            session.entry_count,
            session.malformed_lines,
            session.first_user_text
        );
        assert!(!session.id.is_empty(), "a parsed session must have an id");
        assert!(!session.cwd.is_empty(), "a parsed session must have a cwd");
    }

    // A second pass must not re-read anything that has not changed.
    let again = index.refresh(&root);
    assert_eq!(
        again.re_read, 0,
        "an unchanged tree must be served from cache"
    );
    assert_eq!(again.sessions.len(), report.sessions.len());
}
