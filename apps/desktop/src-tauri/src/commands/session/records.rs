use tauri::State;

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
            events: history
                .events
                .into_iter()
                .map(|mut event| {
                    crate::trace_observer::redact_failure(&mut event);
                    event
                })
                .collect(),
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
