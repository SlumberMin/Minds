//! Terminal commands: open a shell, write to it, resize it, close it.
//!
//! Output is delivered as an event carrying raw bytes, never as text: a shell
//! emits partial UTF-8 and ANSI escapes that only the terminal emulator should
//! decode. The renderer's xterm instance owns that decoding.

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, State};

use minds_terminal::{Size, TerminalEvent, TerminalRegistry};

/// Event name for pty output. The payload is a byte array plus the session id.
pub const TERMINAL_OUTPUT_EVENT: &str = "minds://terminal/output";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOpenDto {
    pub id: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOutputDto {
    pub session_id: String,
    pub data: Vec<u8>,
    /// True for the final event of a session.
    pub exited: bool,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalRpcError {
    pub code: String,
    pub message: String,
}

impl From<minds_terminal::TerminalError> for TerminalRpcError {
    fn from(error: minds_terminal::TerminalError) -> Self {
        let code = match error {
            minds_terminal::TerminalError::UnknownSession => "unknown-session",
            minds_terminal::TerminalError::Spawn(_) => "spawn",
            minds_terminal::TerminalError::Io(_) => "io",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

/// Open a shell in `cwd`, streaming its output to the renderer.
#[tauri::command]
pub fn open_terminal(
    app: AppHandle,
    registry: State<'_, Mutex<TerminalRegistry>>,
    cwd: Option<String>,
    rows: u16,
    cols: u16,
) -> Result<TerminalOpenDto, TerminalRpcError> {
    let mut registry = registry.lock().expect("terminal registry lock");
    let directory = cwd.map(std::path::PathBuf::from);
    let (id, session) = registry.open(directory.as_deref(), None, Size { rows, cols })?;

    // One forwarder per session: it ends when the shell exits, which is also
    // when the renderer should stop waiting for output.
    let session_id = id.clone();
    let handle = app.clone();
    std::thread::Builder::new()
        .name(format!("terminal-forward-{session_id}"))
        .spawn(move || {
            while let Some(event) = session.next_event() {
                let payload = match event {
                    TerminalEvent::Output(data) => TerminalOutputDto {
                        session_id: session_id.clone(),
                        data,
                        exited: false,
                        exit_code: None,
                    },
                    TerminalEvent::Exited(code) => TerminalOutputDto {
                        session_id: session_id.clone(),
                        data: Vec::new(),
                        exited: true,
                        exit_code: code,
                    },
                };
                let _ = handle.emit(TERMINAL_OUTPUT_EVENT, payload);
            }
        })
        .map_err(|error| TerminalRpcError {
            code: "spawn".into(),
            message: error.to_string(),
        })?;

    Ok(TerminalOpenDto { id })
}

/// Send bytes (keystrokes or paste) to a session.
#[tauri::command]
pub fn write_terminal(
    registry: State<'_, Mutex<TerminalRegistry>>,
    session_id: String,
    data: String,
) -> Result<(), TerminalRpcError> {
    let registry = registry.lock().expect("terminal registry lock");
    let session = registry.get(&session_id)?;
    session.write(data.as_bytes())?;
    Ok(())
}

#[tauri::command]
pub fn resize_terminal(
    registry: State<'_, Mutex<TerminalRegistry>>,
    session_id: String,
    rows: u16,
    cols: u16,
) -> Result<(), TerminalRpcError> {
    let registry = registry.lock().expect("terminal registry lock");
    let session = registry.get(&session_id)?;
    session.resize(Size { rows, cols })?;
    Ok(())
}

#[tauri::command]
pub fn close_terminal(
    registry: State<'_, Mutex<TerminalRegistry>>,
    session_id: String,
) -> Result<(), TerminalRpcError> {
    let mut registry = registry.lock().expect("terminal registry lock");
    registry.close(&session_id)?;
    Ok(())
}
