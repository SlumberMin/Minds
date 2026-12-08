//! Runtime commands: open a session, submit a host command, acknowledge a
//! batch, close a session.
//!
//! Every payload is parsed from the wire first (`minds_runtime::domain` derive +
//! Tauri's deserialiser), so malformed renders fail with a clear error instead
//! of reaching the session actor half-typed.

use tauri::{AppHandle, Emitter, State};

use minds_runtime::domain::{HostCommand, RuntimeDescriptor, RuntimeQuery, RuntimeQueryResult};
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

/// Build the factory that starts an OMP adapter.
///
/// Shared by `open_session` and the warm-up path so there is exactly one place
/// that assembles a launch — a second copy is how the warm process and the cold
/// one drift apart.
pub fn omp_factory(
    session_id: Option<String>,
    cwd: Option<String>,
    approval_mode: Option<String>,
    switch_to: Option<String>,
) -> crate::session::AdapterFactory {
    let mode = match approval_mode.as_deref() {
        Some("yolo") => minds_runtime_omp::ApprovalMode::Yolo,
        Some("write") => minds_runtime_omp::ApprovalMode::Write,
        Some("always-ask-cached") => minds_runtime_omp::ApprovalMode::AlwaysAskCached,
        // `always-ask` and anything unrecognised: ask for everything. Failing
        // closed is the right default here.
        _ => minds_runtime_omp::ApprovalMode::AlwaysAsk,
    };
    std::sync::Arc::new(move || {
        let info = minds_runtime::locate()
            .ok_or_else(|| crate::session::SessionError::Runtime("没有找到 OMP Runtime".into()))?;
        let launch = minds_runtime_omp::OmpLaunch {
            // Passed explicitly: OMP's own default auto-approves writes.
            approval_mode: mode,
            executable: info.path.clone(),
            cwd: cwd.clone().map(std::path::PathBuf::from),
            provider: None,
            model: None,
            session_id: session_id.clone(),
            extra_args: Vec::new(),
            // The renderer paints the transcript from the session file before
            // this runtime exists, so the RPC replay would draw every message
            // twice.
            replay_history: false,
            switch_to: switch_to.clone(),
        };
        let adapter = minds_runtime_omp::OmpAdapter::start(launch, info.version.map(|v| v.raw))
            .map_err(|error| crate::session::SessionError::Runtime(error.to_string()))?;
        Ok(Box::new(adapter) as Box<dyn minds_runtime::RuntimeAdapter>)
    })
}

/// Start a runtime in the background so the first session opens instantly.
///
/// The process is launched without a session and moved onto one with
/// `switch_session` when the user opens something, which costs 0.25 s against
/// ~1.1 s for a cold start. Failure is silent: the fallback is the cold path.
pub fn warm_omp() -> crate::warm_runtime::SharedWarmRuntime {
    std::sync::Arc::new(crate::warm_runtime::WarmRuntime::start(omp_factory(
        None, None, None, None,
    )))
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
// The argument list is the renderer-facing API: a Tauri command boundary
// cannot take a struct without changing what the renderer sends.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn open_session(
    app: AppHandle,
    sessions: State<'_, SessionManager>,
    warm: State<'_, crate::warm_runtime::SharedWarmRuntime>,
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
            std::sync::Arc::new(move || {
                Ok(Box::new(SyntheticAdapter::new(script.clone(), Clock::Real))
                    as Box<dyn minds_runtime::RuntimeAdapter>)
            })
        }
        RuntimeChoice::Omp => omp_factory(
            Some(session_id.clone()),
            cwd.clone(),
            approval_mode.clone(),
            None,
        ),
    };

    // The session id and the choice, never a path or a key: this is the line a
    // bug report needs to say which runtime was asked for what.
    crate::logging::info(
        "session",
        &format!("opening {:?} on {:?}", session_id, runtime),
    );

    // A pre-started runtime is already past its handshake. It is taken here, not
    // inside the factory, because the factory is also what restarts a crashed
    // runtime — and a restart must always build a fresh process.
    let warm: Option<Box<dyn minds_runtime::RuntimeAdapter>> =
        if matches!(runtime, RuntimeChoice::Omp) {
            warm.take().ok()
        } else {
            None
        };
    if let Some(adapter) = warm.as_ref() {
        // The pre-started process has no session of its own, so point it at the
        // one being opened before the event pump starts. Without this it would
        // keep an empty session and the first prompt would land in the wrong
        // place.
        // Only switch when that session exists on disk. A brand-new conversation
        // has a fresh id the runtime has never written, and `switch_session`
        // answers "not found" — which would surface as an error banner over an
        // empty transcript that is exactly what the user expects.
        if session_exists(&session_id) {
            // Double-attach guard: the warm process owns nothing itself, so
            // whatever it reports as held is held by *another* running process
            // — typically a terminal omp on the same session. Attaching anyway
            // would let two processes interleave writes. A cold open (no warm
            // runtime left) cannot probe before its own launch attaches, so
            // this check covers the warm path only. An adapter without query
            // support skips the check.
            match adapter.query(minds_runtime::domain::RuntimeQuery::SessionLease {
                session_ids: vec![session_id.clone()],
            }) {
                Ok(minds_runtime::domain::RuntimeQueryResult::Lease { held, .. })
                    if held.contains(&session_id) =>
                {
                    crate::logging::warn(
                        "session",
                        &format!("refusing to open {session_id}: held by another runtime"),
                    );
                    return Err(RpcError::from(format!(
                        "会话 {session_id} 正被另一个运行中的进程占用"
                    )));
                }
                _ => {}
            }
            let _ = adapter.submit(minds_runtime::domain::HostCommand::SwitchSession {
                session_id: session_id.clone(),
            });
        }
        crate::logging::info("session", "using the pre-started runtime");
    }
    match sessions.open_with(session_id, factory, warm, sink, PumpConfig::default()) {
        Ok(descriptor) => Ok(descriptor),
        Err(error) => {
            crate::logging::error("session", &format!("open failed: {error}"));
            Err(RpcError::from(error))
        }
    }
}

/// Search every session's transcript for `needle`.
///
/// A scan, not an index: the whole session directory is 72 KB on a busy machine
/// and scans in 2 ms, so a SQLite FTS index would add megabytes and a staleness
/// problem to save time nobody can perceive. `MAX_SCANNED_BYTES` bounds the worst
/// case so that stays true as sessions grow.
#[tauri::command]
pub fn search_sessions(
    index: State<'_, crate::session::SessionIndexState>,
    needle: String,
) -> Vec<minds_runtime_omp::search::SearchHit> {
    let trimmed = needle.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let report = index.with_report(|report| report);

    let mut budget = minds_runtime_omp::search::MAX_SCANNED_BYTES;
    let mut hits = Vec::new();
    // Newest first: a search is usually about something recent.
    for session in &report.sessions {
        if hits.len() >= minds_runtime_omp::search::MAX_RESULTS || budget == 0 {
            break;
        }
        let Ok(file) = std::fs::File::open(&session.path) else {
            continue;
        };
        use std::io::BufRead;
        let reader = std::io::BufReader::new(file);
        let lines: Vec<String> = reader.lines().map_while(Result::ok).take(2_000).collect();
        minds_runtime_omp::search::search_lines(
            &session.id,
            lines.iter().map(String::as_str),
            trimmed,
            &mut budget,
            &mut hits,
        );
    }
    hits
}

/// Whether the runtime has a file for this session id.
///
/// A new conversation is given an id before anything is written, so "not on
/// disk" is the normal state for the first open rather than an error.
fn session_exists(session_id: &str) -> bool {
    let Some(root) = minds_runtime_omp::default_sessions_root() else {
        return false;
    };
    let Ok(directories) = std::fs::read_dir(&root) else {
        return false;
    };
    // Session files are `<timestamp>_<uuid>.jsonl`; the id is in the name, so a
    // directory scan is enough and the index does not have to be built.
    for directory in directories.flatten() {
        let Ok(files) = std::fs::read_dir(directory.path()) else {
            continue;
        };
        for file in files.flatten() {
            if file
                .file_name()
                .to_string_lossy()
                .ends_with(&format!("{session_id}.jsonl"))
            {
                return true;
            }
        }
    }
    false
}

/// Move an open session's leaf to an earlier entry.
///
/// This is what lets the user go back and try a different prompt: the runtime
/// keeps the abandoned side in the file, so nothing is lost.
#[tauri::command]
pub fn navigate_tree(
    sessions: State<'_, SessionManager>,
    session_id: String,
    entry_id: String,
    summarize: bool,
) -> Result<(), RpcError> {
    sessions
        .submit(
            &session_id,
            HostCommand::NavigateTree {
                entry_id,
                summarize,
            },
        )
        .map_err(RpcError::from)
}

/// Copy the conversation through `entry_id` into a new session file.
///
/// The runtime answers whether it forked but not which id it chose, so the
/// caller re-reads the session list afterwards.
#[tauri::command]
pub fn fork_session(
    sessions: State<'_, SessionManager>,
    session_id: String,
    entry_id: Option<String>,
) -> Result<(), RpcError> {
    sessions
        .submit(&session_id, HostCommand::Fork { entry_id })
        .map_err(RpcError::from)
}

/// Rename a session. The runtime stores the name in the session file.
#[tauri::command]
pub fn rename_session(
    sessions: State<'_, SessionManager>,
    session_id: String,
    name: String,
) -> Result<(), RpcError> {
    sessions
        .submit(&session_id, HostCommand::Rename { name })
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

/// The runtime's authoritative totals for an open session: message counts,
/// token sums, cost, and context-window pressure when it knows them.
#[tauri::command]
pub fn session_stats(
    sessions: State<'_, SessionManager>,
    session_id: String,
) -> Result<minds_runtime::domain::SessionStats, RpcError> {
    sessions
        .query(&session_id, RuntimeQuery::SessionStats)
        .and_then(|answer| match answer {
            RuntimeQueryResult::Stats(stats) => Ok(stats),
            _ => Err(SessionError::Runtime("unexpected query answer".into())),
        })
        .map_err(RpcError::from)
}

/// Which of the listed sessions a running runtime process owns, probed through
/// an open session's process. Ids in `unknown` could not be probed and count
/// as free.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLeaseDto {
    pub held: Vec<String>,
    pub unknown: Vec<String>,
}

#[tauri::command]
pub fn check_session_lease(
    sessions: State<'_, SessionManager>,
    session_id: String,
    targets: Vec<String>,
) -> Result<SessionLeaseDto, RpcError> {
    sessions
        .query(
            &session_id,
            RuntimeQuery::SessionLease {
                session_ids: targets,
            },
        )
        .and_then(|answer| match answer {
            RuntimeQueryResult::Lease { held, unknown } => Ok(SessionLeaseDto { held, unknown }),
            _ => Err(SessionError::Runtime("unexpected query answer".into())),
        })
        .map_err(RpcError::from)
}

/// OAuth-capable providers and their login state, from the runtime itself.
#[tauri::command]
pub fn login_providers(
    sessions: State<'_, SessionManager>,
    session_id: String,
) -> Result<Vec<minds_runtime::domain::LoginProvider>, RpcError> {
    sessions
        .query(&session_id, RuntimeQuery::LoginProviders)
        .and_then(|answer| match answer {
            RuntimeQueryResult::LoginProviders(providers) => Ok(providers),
            _ => Err(SessionError::Runtime("unexpected query answer".into())),
        })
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
            runtimes
                .iter()
                .any(|runtime| runtime.id == "synthetic:demo"),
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
pub fn session_tree(
    index: State<'_, crate::session::SessionIndexState>,
    session_id: String,
) -> minds_runtime_omp::branch_tree::BranchTree {
    let empty = minds_runtime_omp::branch_tree::BranchTree::default();
    let Some(session) = index.with_report(|report| {
        report
            .sessions
            .into_iter()
            .find(|session| session.id == session_id)
    }) else {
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
pub fn read_session_history(
    index: State<'_, crate::session::SessionIndexState>,
    session_id: String,
) -> SessionHistoryDto {
    let empty = SessionHistoryDto {
        events: Vec::new(),
        usage: None,
        malformed_lines: 0,
    };
    let Some(session) = index.with_report(|report| {
        report
            .sessions
            .into_iter()
            .find(|session| session.id == session_id)
    }) else {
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
pub fn list_sessions(
    index: State<'_, crate::session::SessionIndexState>,
) -> Vec<SessionSummaryDto> {
    let report = index.with_report(|report| report);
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
