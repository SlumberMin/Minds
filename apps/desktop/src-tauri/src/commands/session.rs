//! Commands for active sessions and on-disk session records.

mod answers;
pub(crate) mod open;
pub(crate) mod records;
pub(crate) mod submit;

use tauri::State;

use minds_runtime::domain::{HostCommand, RuntimeQuery, RuntimeQueryResult};

use crate::session::{SessionError, SessionManager};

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
pub async fn close_session(
    registry: State<'_, crate::policy_registry::PolicyRegistry>,
    sessions: State<'_, SessionManager>,
    pending: State<'_, crate::approval::PendingApprovals>,
    session_id: String,
) -> Result<(), RpcError> {
    let exit = match sessions.begin_close(
        &session_id,
        pending.inner().clone(),
        registry.inner().clone(),
    ) {
        Ok(exit) => exit,
        Err(SessionError::UnknownSession) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        exit.recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|error| SessionError::Runtime(format!("等待会话关闭失败：{error}")))
    })
    .await
    .map_err(|error| RpcError::from(error.to_string()))?
    .map_err(RpcError::from)
}

/// Delete a session from disk.
///
/// Closes the session first if it is open, then removes its file. The file is
/// looked up through the index, not the id: OMP may rewrite a live session
/// file in place with a *new* header id (observed when a still-running runtime
/// is disposed after the user deleted everything else), so the header id no
/// longer matches the file name the id came from — matching by name made that
/// row undeletable ("会话不存在" forever). The index caches each summary with
/// its path, so deletion follows what the list actually shows. The cwd
/// directory stays: it may hold other conversations.
#[tauri::command]
pub fn delete_session(
    registry: State<'_, crate::policy_registry::PolicyRegistry>,
    sessions: State<'_, SessionManager>,
    pending: State<'_, crate::approval::PendingApprovals>,
    index: State<'_, crate::session::SessionIndexState>,
    session_id: String,
) -> Result<(), String> {
    if let Ok(exit) = sessions.begin_close(
        &session_id,
        pending.inner().clone(),
        registry.inner().clone(),
    ) {
        exit.recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|_| "会话尚未停止，未删除文件。请稍后重试。".to_owned())?;
    }
    let _lease = sessions
        .reserve(&session_id)
        .map_err(|error| error.to_string())?;
    pending.forget_session(&session_id);
    registry.remove(&session_id);
    let file = index
        .with_report(|report| {
            report
                .sessions
                .iter()
                .find(|session| session.id == session_id)
                .map(|session| session.path.clone())
        })
        .ok_or_else(|| "会话不存在".to_string())?;
    // One retry: a just-stopped runtime may still hold the file handle for
    // a moment on Windows.
    match std::fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(first) => {
            std::thread::sleep(std::time::Duration::from_millis(200));
            std::fs::remove_file(&file)
                .map_err(|_| format!("删除失败：{first}；会话文件仍在，可能仍被运行时占用"))
        }
    }
}

/// Sessions the shell still holds open, so the renderer can reconcile its view
/// after a webview reload without leaking a slot.
#[tauri::command]
pub fn list_open_sessions(sessions: State<'_, SessionManager>) -> Vec<String> {
    sessions.open_sessions()
}

/// What the host knows about an open session, without asking the runtime.
///
/// A session whose binding was broadcast before the renderer could listen used
/// to sit at "connecting" forever. This is the answer to "what does the host
/// think this session is doing", and `null` when the host holds no such session.
#[tauri::command]
pub fn session_snapshot(
    sessions: State<'_, SessionManager>,
    session_id: String,
) -> Option<crate::session::SessionSnapshot> {
    sessions.snapshot(&session_id)
}

/// The batches a session delivered after `after_seq`.
///
/// Replay is per session and bounded: it covers what the host still retains, and
/// `complete` says whether nothing in between was evicted.
#[tauri::command]
pub fn replay_session_batches(
    sessions: State<'_, SessionManager>,
    session_id: String,
    after_seq: u64,
) -> Option<crate::session::SessionReplay> {
    sessions.replay(&session_id, after_seq)
}
