//! PTY-backed terminal sessions.
//!
//! One session is one shell in a pseudo-terminal: keystrokes go in, output comes
//! back as bytes. The renderer never spawns a process — it asks this crate for a
//! session and writes to it, so the process tree and the working directory stay
//! under the shell's control.
//!
//! Design notes:
//!
//! - Reading happens on a dedicated thread per session; the reader pushes
//!   `TerminalEvent`s into a channel. A terminal that blocks the UI thread is
//!   worse than no terminal.
//! - Output is forwarded as raw bytes, never as text: a shell emits partial
//!   UTF-8 sequences and ANSI escapes that only the terminal emulator should
//!   interpret.
//! - On Windows the ConPTY layer emits a device-status query (`ESC[6n`) at
//!   startup and waits for the terminal's reply before painting. The renderer's
//!   xterm answers it; a headless caller must not expect output before it does,
//!   which is why the tests below answer the query themselves.
//! - A session is closed explicitly or when its shell exits; dropping the
//!   handle kills the child so an orphan cannot outlive the app.

use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Terminal dimensions, in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Default for Size {
    fn default() -> Self {
        Self { rows: 24, cols: 80 }
    }
}

/// What the host receives from a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    /// Raw bytes from the pty. Kept as bytes: the terminal emulator decodes them.
    Output(Vec<u8>),
    /// The shell exited with this code (`None` when it was signalled).
    Exited(Option<i32>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    UnknownSession,
    Spawn(String),
    Io(String),
}

impl std::fmt::Display for TerminalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownSession => write!(f, "unknown terminal session"),
            Self::Spawn(message) => write!(f, "cannot start the shell: {message}"),
            Self::Io(message) => write!(f, "{message}"),
        }
    }
}

/// A live terminal.
pub struct TerminalSession {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    /// `None` once closed. Taking the master is what unblocks the reader: the
    /// pty delivers EOF only when every handle to it is gone.
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    /// Wrapped in a mutex because `Receiver` is `Send` but not `Sync`, and a
    /// session must be shareable behind an `Arc`.
    events: Mutex<Receiver<TerminalEvent>>,
}

impl TerminalSession {
    /// Start a shell in `cwd`.
    ///
    /// `shell` is the program to run; `None` picks the platform default, which is
    /// what the user expects from "open a terminal here".
    pub fn spawn(
        cwd: Option<&std::path::Path>,
        shell: Option<&str>,
        size: Size,
    ) -> Result<Self, TerminalError> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: size.rows,
                cols: size.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| TerminalError::Spawn(error.to_string()))?;

        let program = shell.map(str::to_owned).unwrap_or_else(default_shell);
        let mut command = CommandBuilder::new(program);
        if let Some(cwd) = cwd {
            command.cwd(strip_verbatim(cwd));
        }
        command.env("TERM", "xterm-256color");
        // Marks the session as running under Minds, so a shell profile can adapt
        // without guessing from the process tree.
        command.env("MINDS_TERMINAL", "1");

        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| TerminalError::Spawn(error.to_string()))?;

        // The slave handle must be dropped or the read side never sees EOF.
        drop(pair.slave);

        let writer = pair
            .master
            .take_writer()
            .map_err(|error| TerminalError::Spawn(error.to_string()))?;
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| TerminalError::Spawn(error.to_string()))?;

        let (sender, events) = channel();
        let child_for_reader = Arc::new(Mutex::new(None::<i32>));

        std::thread::Builder::new()
            .name("minds-terminal".into())
            .spawn({
                let child_for_reader = Arc::clone(&child_for_reader);
                move || {
                    let mut buffer = [0u8; 8192];
                    loop {
                        match reader.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(count) => {
                                if sender
                                    .send(TerminalEvent::Output(buffer[..count].to_vec()))
                                    .is_err()
                                {
                                    // The host dropped the receiver: nothing left to do.
                                    return;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    let code = child_for_reader.lock().ok().and_then(|code| *code);
                    let _ = sender.send(TerminalEvent::Exited(code));
                }
            })
            .map_err(|error| TerminalError::Spawn(error.to_string()))?;

        Ok(Self {
            writer: Arc::new(Mutex::new(writer)),
            master: Arc::new(Mutex::new(Some(pair.master))),
            child: Arc::new(Mutex::new(child)),
            events: Mutex::new(events),
        })
    }

    /// Send keystrokes or paste data. Bytes, because a terminal input is bytes.
    pub fn write(&self, data: &[u8]) -> Result<(), TerminalError> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| TerminalError::Io("lock".into()))?;
        writer
            .write_all(data)
            .and_then(|()| writer.flush())
            .map_err(|error| TerminalError::Io(error.to_string()))
    }

    /// Resize the pty. The shell learns about it through SIGWINCH, so a
    /// full-screen program can redraw.
    pub fn resize(&self, size: Size) -> Result<(), TerminalError> {
        let master = self
            .master
            .lock()
            .map_err(|_| TerminalError::Io("lock".into()))?;
        let Some(master) = master.as_ref() else {
            return Err(TerminalError::Io("session is closed".into()));
        };
        master
            .resize(PtySize {
                rows: size.rows,
                cols: size.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| TerminalError::Io(error.to_string()))
    }

    /// Wait for the next event. `None` means the stream ended.
    ///
    /// One caller at a time: a terminal has a single consumer, and serialising
    /// here is simpler than making the channel shareable.
    pub fn next_event_timeout(&self, timeout: std::time::Duration) -> Option<TerminalEvent> {
        let receiver = self.events.lock().ok()?;
        match receiver.recv_timeout(timeout) {
            Ok(event) => Some(event),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
        }
    }

    /// Blocking receive; `None` when the stream ended.
    pub fn next_event(&self) -> Option<TerminalEvent> {
        let receiver = self.events.lock().ok()?;
        receiver.recv().ok()
    }

    /// Whether the stream has ended (the shell exited).
    pub fn is_finished(&self) -> bool {
        self.events
            .lock()
            .map(|rx| rx.try_recv().is_err())
            .unwrap_or(true)
    }

    /// Kill the shell and close the pty. Idempotent.
    ///
    /// Killing the child is not enough: the read side only sees EOF once the
    /// master is dropped, and the reader thread would otherwise outlive the
    /// closed master and never report `Exited`. Taking the master out of the
    /// mutex (replacing it is impossible for a trait object) means the lock is
    /// held while the last reader reference goes away, which is exactly what
    /// produces the EOF.
    pub fn close(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Taking the master is what makes the reader see EOF; the writer is
        // flushed first so nothing already typed is lost.
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.flush();
        }
        if let Ok(mut master) = self.master.lock() {
            drop(master.take());
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// A path a shell will accept as its working directory.
///
/// Workspace roots come from `canonicalize`, which on Windows returns a
/// verbatim path (`\\?\D:\work`). `cmd.exe` reads that prefix as a UNC path and
/// refuses to start there, printing "UNC paths are not supported. Defaulting to
/// Windows directory" — which is exactly what the user then sees. The prefix
/// carries no meaning for a working directory, so it is removed.
fn strip_verbatim(path: &std::path::Path) -> std::path::PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => std::path::PathBuf::from(rest),
        None => path.to_path_buf(),
    }
}

/// The shell a user expects from "open a terminal here".
///
/// On Windows, prefers PowerShell 7 (pwsh) if available, then Windows PowerShell,
/// then falls back to cmd.exe. PowerShell handles ANSI properly; cmd.exe does not.
pub fn default_shell() -> String {
    if cfg!(windows) {
        // Try PowerShell 7 first (pwsh.exe), then Windows PowerShell (powershell.exe)
        if which("pwsh").is_some() {
            return "pwsh".to_string();
        }
        if which("powershell").is_some() {
            return "powershell.exe".to_string();
        }
        // Fall back to cmd.exe if no PowerShell is available
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string())
    } else {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
    }
}

/// Check if a program is available on PATH.
fn which(program: &str) -> Option<String> {
    let path = std::env::var("PATH").ok()?;
    let separator = if cfg!(windows) { ";" } else { ":" };
    let extension = if cfg!(windows) { ".exe" } else { "" };

    for dir in path.split(separator) {
        let candidate = std::path::Path::new(dir).join(format!("{}{}", program, extension));
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

/// A registry of live sessions, keyed by an opaque id.
#[derive(Default)]
pub struct TerminalRegistry {
    sessions: std::collections::BTreeMap<String, Arc<TerminalSession>>,
    next_id: u64,
}

impl TerminalRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(
        &mut self,
        cwd: Option<&std::path::Path>,
        shell: Option<&str>,
        size: Size,
    ) -> Result<(String, Arc<TerminalSession>), TerminalError> {
        let session = TerminalSession::spawn(cwd, shell, size)?;
        self.next_id += 1;
        let id = format!("term-{}", self.next_id);
        let session = Arc::new(session);
        self.sessions.insert(id.clone(), Arc::clone(&session));
        Ok((id, session))
    }

    pub fn get(&self, id: &str) -> Result<Arc<TerminalSession>, TerminalError> {
        self.sessions
            .get(id)
            .cloned()
            .ok_or(TerminalError::UnknownSession)
    }

    /// Close and forget a session.
    pub fn close(&mut self, id: &str) -> Result<(), TerminalError> {
        let session = self
            .sessions
            .remove(id)
            .ok_or(TerminalError::UnknownSession)?;
        session.close();
        Ok(())
    }

    pub fn close_all(&mut self) {
        for (_, session) in std::mem::take(&mut self.sessions) {
            session.close();
        }
    }

    pub fn ids(&self) -> Vec<String> {
        self.sessions.keys().cloned().collect()
    }
}

impl Drop for TerminalRegistry {
    fn drop(&mut self) {
        self.close_all();
    }
}

/// Shared sender type, so callers need one import.
pub type EventSender = Sender<TerminalEvent>;

#[cfg(test)]
mod tests {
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
        let error =
            TerminalSession::spawn(None, Some("definitely-not-a-shell-xyz"), Size::default());
        assert!(matches!(error, Err(TerminalError::Spawn(_))));
    }
}
