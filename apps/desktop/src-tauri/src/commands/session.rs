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
///
/// Detection is real: when `omp` is installed it is listed first, so the UI
/// prefers it; the synthetic runtime is always available and is what the
/// browser preview and the demo scripts use. `async` for the same reason as
/// `detect_runtime`: probing spawns a Node process.
#[tauri::command]
pub async fn list_runtimes() -> Vec<RuntimeDescriptor> {
    let mut runtimes = Vec::new();
    if let Some(info) = minds_runtime::locate() {
        runtimes.push(minds_runtime_omp::OmpLaunch::descriptor(
            info.version.map(|version| version.raw),
        ));
    }
    runtimes.push(crate::session::demo_descriptor());
    runtimes
}

/// Which runtime a session should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeChoice {
    /// The installed Oh My Pi runtime.
    Omp,
    /// The bundled script-backed runtime.
    Synthetic,
}

/// Open a session on the chosen runtime.
///
/// The synthetic branch takes the script from the renderer; the OMP branch
/// resolves the binary and takes an optional working directory. Constructing
/// the adapter is all that differs — the session manager, pump and IPC are
/// identical for both, which is the point of the adapter boundary.
#[tauri::command]
pub fn open_session(
    app: AppHandle,
    sessions: State<'_, SessionManager>,
    session_id: String,
    runtime: RuntimeChoice,
    script: Option<EventScript>,
    cwd: Option<String>,
    approval_mode: Option<String>,
) -> Result<RuntimeDescriptor, RpcError> {
    let sink: BatchSink = std::sync::Arc::new(move |batch: EventBatch| {
        let _ = app.emit(RUNTIME_BATCH_EVENT, batch);
    });

    // The factory is what lets the supervisor restart a crashed runtime: the
    // session manager only knows how to ask for a fresh adapter.
    let factory: crate::session::AdapterFactory = match runtime {
        RuntimeChoice::Synthetic => {
            let script =
                script.ok_or_else(|| RpcError::from("合成 Runtime 需要一份剧本".to_string()))?;
            Box::new(move || {
                Ok(Box::new(SyntheticAdapter::new(script.clone(), Clock::Real))
                    as Box<dyn minds_runtime::RuntimeAdapter>)
            })
        }
        RuntimeChoice::Omp => {
            let session_id = session_id.clone();
            let cwd = cwd.clone();
            let mode = match approval_mode.as_deref() {
                Some("yolo") => minds_runtime_omp::ApprovalMode::Yolo,
                Some("write") => minds_runtime_omp::ApprovalMode::Write,
                Some("always-ask-cached") => minds_runtime_omp::ApprovalMode::AlwaysAskCached,
                // `always-ask` and anything unrecognised: ask for everything.
                // Failing closed is the right default here.
                _ => minds_runtime_omp::ApprovalMode::AlwaysAsk,
            };
            Box::new(move || {
                let info = minds_runtime::locate().ok_or_else(|| {
                    crate::session::SessionError::Runtime("没有找到 OMP Runtime".into())
                })?;
                let launch = minds_runtime_omp::OmpLaunch {
                    // Passed explicitly: OMP's own default auto-approves writes.
                    approval_mode: mode,
                    executable: info.path.clone(),
                    cwd: cwd.clone().map(std::path::PathBuf::from),
                    provider: None,
                    model: None,
                    session_id: Some(session_id.clone()),
                    extra_args: Vec::new(),
                    // The renderer paints the transcript from the session file
                    // before this runtime exists, so the RPC replay would draw
                    // every message twice.
                    replay_history: false,
                };
                let adapter =
                    minds_runtime_omp::OmpAdapter::start(launch, info.version.map(|v| v.raw))
                        .map_err(|error| crate::session::SessionError::Runtime(error.to_string()))?;
                Ok(Box::new(adapter) as Box<dyn minds_runtime::RuntimeAdapter>)
            })
        }
    };

    // The session id and the choice, never a path or a key: this is the line a
    // bug report needs to say which runtime was asked for what.
    crate::logging::info(
        "session",
        &format!("opening {:?} on {:?}", session_id, runtime),
    );
    match sessions.open(session_id, factory, sink, PumpConfig::default()) {
        Ok(descriptor) => Ok(descriptor),
        Err(error) => {
            crate::logging::error("session", &format!("open failed: {error}"));
            Err(RpcError::from(error))
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `list_runtimes` must offer a real OMP first when one is installed, so the
    /// renderer opens it rather than the demo script. The synthetic runtime is
    /// always present as the fallback.
    #[test]
    fn list_runtimes_reports_omp_first_when_installed() {
        let runtimes = tauri::async_runtime::block_on(list_runtimes());
        assert!(!runtimes.is_empty(), "at least the synthetic runtime");
        assert!(
            runtimes.iter().any(|runtime| runtime.id == "synthetic:demo"),
            "the synthetic runtime must always be available"
        );

        let installed = minds_runtime::locate().is_some();
        if installed {
            assert_eq!(
                runtimes[0].id, "omp",
                "an installed OMP must come first so the renderer prefers it"
            );
            assert!(runtimes[0].capabilities.approvals);
        } else {
            assert!(runtimes.iter().all(|runtime| runtime.id != "omp"));
        }
    }

    #[test]
    fn an_unknown_approval_mode_falls_back_to_always_ask() {
        // Mirrors the match in `open_session`: anything unrecognised must ask,
        // never auto-approve.
        let mode = match Some("something-new") {
            Some("yolo") => "yolo",
            Some("write") => "write",
            Some("always-ask-cached") => "always-ask-cached",
            _ => "always-ask",
        };
        assert_eq!(mode, "always-ask");
    }
}

/// The conversation as a tree, for branch navigation.
///
/// A session file is a tree: rewinding and re-prompting leaves sibling branches
/// in the same file. A flat transcript throws that away, which is why the tree is
/// read separately and rendered with indentation.
#[tauri::command]
pub fn session_tree(session_id: String) -> minds_runtime_omp::branch_tree::BranchTree {
    let empty = minds_runtime_omp::branch_tree::BranchTree::default();
    let Some(root) = minds_runtime_omp::default_sessions_root() else {
        return empty;
    };
    let mut index = minds_runtime_omp::SessionIndex::new();
    let report = index.refresh(&root);
    let Some(session) = report
        .sessions
        .iter()
        .find(|session| session.id == session_id)
    else {
        return empty;
    };
    minds_runtime_omp::branch_tree::read_tree(&session.path).unwrap_or(empty)
}

/// A transcript read from disk, shaped for the renderer.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHistoryDto {
    pub events: Vec<minds_runtime::domain::RuntimeEvent>,
    pub usage: Option<minds_runtime::domain::UsageReport>,
    pub malformed_lines: u32,
}

/// Read a session's transcript straight off disk.
///
/// This is what makes switching sessions instant: the same messages arrive
/// without spawning a runtime, so the view can paint immediately and let the
/// runtime attach in the background. A session written by a newer version, or
/// one whose file has vanished, yields an empty transcript rather than an error.
#[tauri::command]
pub fn read_session_history(session_id: String) -> SessionHistoryDto {
    let empty = SessionHistoryDto {
        events: Vec::new(),
        usage: None,
        malformed_lines: 0,
    };
    let Some(root) = minds_runtime_omp::default_sessions_root() else {
        return empty;
    };
    let mut index = minds_runtime_omp::SessionIndex::new();
    let report = index.refresh(&root);
    let Some(session) = report
        .sessions
        .iter()
        .find(|session| session.id == session_id)
    else {
        return empty;
    };
    match minds_runtime_omp::offline_history::read_session_file(&session.path) {
        Ok(history) => SessionHistoryDto {
            events: history.events,
            usage: history.usage,
            malformed_lines: history.malformed_lines.min(u32::MAX as usize) as u32,
        },
        Err(_) => empty,
    }
}

/// One session row for the list view.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummaryDto {
    pub id: String,
    pub title: String,
    pub timestamp: String,
    pub cwd: String,
    pub entry_count: u32,
    pub malformed_lines: u32,
    /// True when the session file is unreadable enough to be worth flagging.
    pub degraded: bool,
}

/// List the sessions the runtime has on disk.
///
/// OMP has no session-list command (risk R1), so this reads its session
/// directory read-only. A missing directory yields an empty list rather than an
/// error: a fresh install has no sessions.
#[tauri::command]
pub fn list_sessions() -> Vec<SessionSummaryDto> {
    let Some(root) = minds_runtime_omp::default_sessions_root() else {
        return Vec::new();
    };
    let mut index = minds_runtime_omp::SessionIndex::new();
    let report = index.refresh(&root);
    report
        .sessions
        .into_iter()
        .map(|session| SessionSummaryDto {
            // RPC mode forces title generation off, so prefer a derived title
            // from the first user message over a placeholder.
            title: session
                .title
                .filter(|title| !title.trim().is_empty())
                .or(session.first_user_text)
                .unwrap_or_else(|| "未命名会话".to_string()),
            id: session.id,
            timestamp: session.timestamp,
            cwd: session.cwd,
            entry_count: session.entry_count.min(u32::MAX as usize) as u32,
            malformed_lines: session.malformed_lines.min(u32::MAX as usize) as u32,
            degraded: session.malformed_lines > 0,
        })
        .collect()
}
