//! Memory commands (ADR-0024): thin Tauri layer over `minds-memory`.
//! Scope is always derived from the workspace id on the host side, so the
//! renderer cannot read another project's memories (OWASP LLM08). Writes
//! come only from explicit user actions in the UI.

use std::path::PathBuf;

use minds_memory::{Memory, MemoryDraft, MemoryHit, MemoryOp, MemoryStore, Scope};
use tauri::Manager;

fn store<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<MemoryStore, String> {
    let base: PathBuf = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(MemoryStore::new(minds_memory::default_memory_root(&base)))
}

fn scope(workspace_id: Option<String>) -> Scope {
    workspace_id.map_or(Scope::Global, Scope::Project)
}

/// Whether "本会话都允许" is enabled for memory approvals.
#[tauri::command]
pub fn memory_session_override_enabled(
    approvals: tauri::State<'_, crate::memory_approval::MemoryApprovals>,
) -> bool {
    approvals.session_override_enabled()
}

/// Toggle "本会话都允许" for memory approvals in this session.
#[tauri::command]
pub fn memory_set_session_override(
    approvals: tauri::State<'_, crate::memory_approval::MemoryApprovals>,
    enabled: bool,
) {
    approvals.set_session_override(enabled);
}

#[tauri::command]
pub async fn list_memories<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    workspace_id: Option<String>,
) -> Result<Vec<Memory>, String> {
    let store = store(&app)?;
    tauri::async_runtime::spawn_blocking(move || store.list(&scope(workspace_id)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_memories<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    workspace_id: Option<String>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<MemoryHit>, String> {
    let store = store(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        store.search(
            &query,
            &scope(workspace_id),
            limit.unwrap_or(8).clamp(1, 50),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn upsert_memory<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    workspace_id: Option<String>,
    id: Option<String>,
    title: String,
    body: String,
    invalidate: Option<bool>,
) -> Result<MemoryOp, String> {
    let store = store(&app)?;
    let draft = MemoryDraft {
        id,
        title,
        body,
        invalidate: invalidate.unwrap_or(false),
    };
    tauri::async_runtime::spawn_blocking(move || store.upsert(&scope(workspace_id), draft))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
