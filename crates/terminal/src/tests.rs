use super::*;
use std::time::Duration;

#[test]
fn a_verbatim_working_directory_loses_its_prefix() {
    let verbatim = std::path::Path::new(r"\\?\D:\work\repo");
    let stripped = strip_verbatim(verbatim);
    assert_eq!(stripped, std::path::PathBuf::from(r"D:\work\repo"));
}

#[test]
fn an_ordinary_working_directory_is_unchanged() {
    let path = std::path::Path::new("/home/user/repo");
    assert_eq!(strip_verbatim(path), path);
}

/// Answer ConPTY's cursor-position query, which it waits for before
/// painting anything. xterm does this for real; a test must do it by hand.
fn answer_device_status(session: &TerminalSession, bytes: &[u8]) {
    if bytes.windows(4).any(|window| window == b"[6n") {
        let _ = session.write(b"[1;1R");
    }
}

fn read_until(session: &TerminalSession, needle: &[u8], timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    let mut seen = Vec::new();
    while std::time::Instant::now() < deadline {
        match session.next_event_timeout(Duration::from_millis(50)) {
            Some(TerminalEvent::Output(bytes)) => {
                answer_device_status(session, &bytes);
                seen.extend_from_slice(&bytes);
                if seen.windows(needle.len()).any(|window| window == needle) {
                    return true;
                }
            }
            Some(TerminalEvent::Exited(_)) => return false,
            None => continue,
        }
    }
    false
}

#[test]
fn a_shell_starts_and_echoes_output() {
    let session = TerminalSession::spawn(None, None, Size::default()).expect("spawn");
    // `echo` works in every shell we might pick; the marker avoids matching
    // the shell's own banner.
    session.write(b"echo MINDS_PTY_OK\n").expect("write");
    assert!(
        read_until(&session, b"MINDS_PTY_OK", Duration::from_secs(10)),
        "the shell must echo the marker"
    );
    session.close();
}

#[test]
fn the_working_directory_is_honoured() {
    let dir = std::env::temp_dir();
    let session = TerminalSession::spawn(Some(&dir), None, Size::default()).expect("spawn");
    // `pwd` is POSIX; PowerShell aliases it. Print the temp dir's last
    // segment, which both shells produce.
    session.write(b"pwd\n").expect("write");
    let leaf = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !leaf.is_empty() {
        assert!(
            read_until(&session, leaf.as_bytes(), Duration::from_secs(10)),
            "pwd must report the requested directory"
        );
    }
    session.close();
}

#[test]
fn resizing_is_accepted() {
    let session = TerminalSession::spawn(None, None, Size::default()).expect("spawn");
    session
        .resize(Size {
            rows: 40,
            cols: 120,
        })
        .expect("resize");
    session.close();
}

#[test]
fn closing_a_session_ends_its_event_stream() {
    let session = TerminalSession::spawn(None, None, Size::default()).expect("spawn");
    session.close();
    // Drain until the stream ends; a hang here would mean the reader thread
    // never saw EOF.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if session.next_event().is_none() {
            return;
        }
    }
    panic!("the event stream never ended after close");
}

#[test]
fn the_registry_hands_out_opaque_ids_and_tracks_sessions() {
    let mut registry = TerminalRegistry::new();
    let (id, session) = registry.open(None, None, Size::default()).expect("open");
    assert!(id.starts_with("term-"));
    assert!(registry.get(&id).is_ok());
    assert_eq!(registry.ids(), vec![id.clone()]);
    registry.close(&id).expect("close");
    assert!(registry.ids().is_empty());
    assert!(matches!(
        registry.get(&id),
        Err(TerminalError::UnknownSession)
    ));
    let _ = session;
}

#[test]
fn an_unknown_session_is_reported() {
    let registry = TerminalRegistry::new();
    assert!(matches!(
        registry.get("nope"),
        Err(TerminalError::UnknownSession)
    ));
}

#[test]
fn a_nonexistent_shell_fails_with_a_clear_error() {
    let error = TerminalSession::spawn(None, Some("definitely-not-a-shell-xyz"), Size::default());
    assert!(matches!(error, Err(TerminalError::Spawn(_))));
}
