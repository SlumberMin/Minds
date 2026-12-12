//! Commands for active sessions and on-disk session records.

pub(crate) mod open;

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

/// Submit one host command to an open session.
///
/// An answer to an approval is reviewed here, before it can reach the runtime:
/// the host checks it against the request it recorded itself, the user's path
/// rules and the `PermissionRequest` hooks, and refuses anything that would
/// allow what those forbid (ADR-0012). It never approves on the user's behalf.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn submit_command(
    app: tauri::AppHandle,
    sessions: State<'_, SessionManager>,
    pending: State<'_, crate::approval::PendingApprovals>,
    policy: State<'_, crate::approval::ApprovalPolicyState>,
    workspaces: State<'_, std::sync::Mutex<minds_workspace::WorkspaceRegistry>>,
    policy_registry: State<'_, crate::policy_registry::PolicyRegistry>,
    session_id: String,
    command: HostCommand,
) -> Result<(), RpcError> {
    // L4 task contract: prepend the structured block once the user actually
    // sends a prompt (ADR-0019, Q1-A). Recorded claims feed the evidence
    // observer for the turn verdict.
    let command = match command {
        HostCommand::Prompt { text, images } => {
            // L5: memory hits scoped to the session's workspace (ADR-0024).
            let located = sessions
                .snapshot(&session_id)
                .and_then(|snapshot| snapshot.cwd)
                .and_then(|cwd| {
                    let registry = workspaces.lock().ok()?;
                    let (id, _) = registry.locate(std::path::Path::new(&cwd))?;
                    let root = registry.root(&id).ok().map(std::path::Path::to_path_buf);
                    Some((id, root))
                });
            let (workspace_id, workspace_root) = match located {
                Some((id, root)) => (Some(id), root),
                None => (None, None),
            };
            // ADR-0029: explicit "记住：" lines in the user's own prompt become
            // Confirm cards; nothing is written until the user accepts.
            // If session override is enabled, candidates are auto-approved.
            {
                use tauri::Manager;
                let scope = workspace_id
                    .clone()
                    .map_or(minds_memory::Scope::Global, minds_memory::Scope::Project);
                let store = app
                    .path()
                    .app_data_dir()
                    .map(|base| {
                        minds_memory::MemoryStore::new(minds_memory::default_memory_root(&base))
                    })
                    .ok();
                if let Some(store) = store {
                    for card in app
                        .state::<crate::memory_approval::MemoryApprovals>()
                        .propose(&scope, &text, &store)
                    {
                        let _ = sessions.inject(
                            &session_id,
                            minds_runtime::domain::RuntimeEvent::UiRequested { request: card },
                        );
                    }
                }
            }
            let text = crate::capability_inject::with_hints(text);
            let text =
                crate::context_inject::with_context(&app, workspace_id, workspace_root, text);
            let text = match policy_registry.get(&session_id) {
                Some((session_policy, observer)) => session_policy.prepare(&text, &observer),
                None => text,
            };
            HostCommand::Prompt { text, images }
        }
        other => other,
    };
    if let HostCommand::AnswerUi { answer } = &command
        && let Some(request) = pending.get(&session_id, answer.request_id())
    {
        let review = minds_runtime::approval::review_answer(
            &policy.get(),
            &request,
            answer,
            &crate::approval::match_options(&app),
            Some(&session_id),
        );
        if let Some(refusal) = &review.refusal {
            let message = crate::approval::refusal_message(refusal);
            crate::logging::warn(
                "approval",
                &format!("refused an answer to {}: {refusal:?}", request.request_id),
            );
            return Err(RpcError {
                code: "approval-denied".into(),
                message,
            });
        }
        if review.intent == minds_runtime::domain::ApprovalIntent::Approve {
            crate::approval::snapshot_before_write(&app, &workspaces, &request);
        }
        pending.remove(&session_id, answer.request_id());
    }
    // A tool approval card is the host's own (S4): its answer, reviewed above
    // like any other, wakes the waiting tool call and never reaches the runtime.
    if let HostCommand::AnswerUi { answer } = &command
        && crate::tool_approval::HostToolApprover::owns(answer.request_id())
    {
        use tauri::Manager;
        app.state::<crate::tool_approval::HostToolApprover>()
            .resolve(answer);
        return Ok(());
    }
    // Memory approval cards are the host's own (ADR-0029): never forwarded.
    if let HostCommand::AnswerUi { answer } = &command
        && crate::memory_approval::MemoryApprovals::owns(answer.request_id())
    {
        use tauri::Manager;
        let base = app.path().app_data_dir().map_err(|e| RpcError {
            code: "memory".into(),
            message: e.to_string(),
        })?;
        let store = minds_memory::MemoryStore::new(minds_memory::default_memory_root(&base));
        app.state::<crate::memory_approval::MemoryApprovals>()
            .resolve(&store, answer);
        return Ok(());
    }
    // Anything still unclaimed here must be a known non-approval question.
    // An answer to a request the host never recorded — evicted, lost, or
    // fabricated — is refused rather than forwarded unreviewed: forwarding
    // it could approve a tool call the host's rules would have denied.
    if let HostCommand::AnswerUi { answer } = &command
        && !pending.is_other_request(&session_id, answer.request_id())
    {
        return Err(RpcError {
            code: "approval-denied".into(),
            message: "未找到对应的待决请求，已拒绝转发该答复。".into(),
        });
    }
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
    pending: State<'_, crate::approval::PendingApprovals>,
    session_id: String,
) -> Result<(), RpcError> {
    pending.forget_session(&session_id);
    sessions.close(&session_id).map_err(RpcError::from)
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
    sessions: State<'_, SessionManager>,
    pending: State<'_, crate::approval::PendingApprovals>,
    index: State<'_, crate::session::SessionIndexState>,
    session_id: String,
) -> Result<(), String> {
    if sessions.open_sessions().contains(&session_id) {
        pending.forget_session(&session_id);
        sessions
            .close(&session_id)
            .map_err(|e| format!("无法关闭会话：{e}"))?;
        // close() only sends the stop control; the session thread releases
        // its slot asynchronously. Deleting the file first would race the
        // dying runtime rewriting it (resurrection) or holding it open on
        // Windows (spurious failure). Wait briefly for the slot to go.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while sessions.open_sessions().contains(&session_id) && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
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
