//! Runtime commands: open a session, submit a host command, acknowledge a
//! batch, close a session.
//!
//! Every payload is parsed from the wire first (`minds_runtime::domain` derive +
//! Tauri's deserialiser), so malformed renders fail with a clear error instead
//! of reaching the session actor half-typed.

use tauri::{AppHandle, Emitter, State};

use minds_runtime::domain::{HostCommand, RuntimeDescriptor};
use minds_runtime::pump::{EventBatch, PumpConfig};
use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};

use crate::session::{BatchSink, SessionError, SessionManager};

/// Event name the renderer listens on. Batches carry their own `seq`.
pub const RUNTIME_BATCH_EVENT: &str = "minds://runtime/batch";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcError {
    pub code: String,
    pub message: String,
}

impl From<SessionError> for RpcError {
    fn from(error: SessionError) -> Self {
        let code = match error {
            SessionError::AlreadyOpen { .. } => "session-already-open",
            SessionError::UnknownSession => "unknown-session",
            SessionError::Runtime(_) => "runtime-error",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

impl From<String> for RpcError {
    fn from(message: String) -> Self {
        Self {
            code: "invalid-request".into(),
            message,
        }
    }
}

/// Report the runtimes this build can start.
#[tauri::command]
pub fn list_runtimes() -> Vec<RuntimeDescriptor> {
    vec![crate::session::demo_descriptor()]
}

/// Open a session backed by the bundled synthetic script.
///
/// Phase 1, line A: no OMP required. Line B replaces the adapter construction
/// here with the OMP adapter; nothing else in this file changes.
#[tauri::command]
pub fn open_session(
    app: AppHandle,
    sessions: State<'_, SessionManager>,
    session_id: String,
    script: EventScript,
) -> Result<RuntimeDescriptor, RpcError> {
    let sink: BatchSink = std::sync::Arc::new(move |batch: EventBatch| {
        let _ = app.emit(RUNTIME_BATCH_EVENT, batch);
    });

    sessions
        .open(
            session_id,
            Box::new(SyntheticAdapter::new(script, Clock::Real)),
            sink,
            PumpConfig::default(),
        )
        .map_err(RpcError::from)
}

/// Submit one host command to an open session.
#[tauri::command]
pub fn submit_command(
    sessions: State<'_, SessionManager>,
    session_id: String,
    command: HostCommand,
) -> Result<(), RpcError> {
    sessions
        .submit(&session_id, command)
        .map_err(RpcError::from)
}

/// Acknowledge receipt of a batch, which lets the pump tighten its cadence.
#[tauri::command]
pub fn ack_batch(
    sessions: State<'_, SessionManager>,
    session_id: String,
    seq: u64,
) -> Result<(), RpcError> {
    sessions.ack(&session_id, seq).map_err(RpcError::from)
}

#[tauri::command]
pub fn close_session(
    sessions: State<'_, SessionManager>,
    session_id: String,
) -> Result<(), RpcError> {
    sessions.close(&session_id).map_err(RpcError::from)
}

/// Sessions the shell still holds open, so the renderer can reconcile its view
/// after a webview reload without leaking a slot.
#[tauri::command]
pub fn list_open_sessions(sessions: State<'_, SessionManager>) -> Vec<String> {
    sessions.open_sessions()
}
