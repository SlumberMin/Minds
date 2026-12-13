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

/// Memory consent belongs to the open session that produced the card.
fn memory_card(
    policies: &crate::policy_registry::PolicyRegistry,
    session_id: &str,
    request_id: &str,
) -> Result<crate::memory_approval::MemoryApprovals, String> {
    policies
        .get(session_id)
        .map(|(session, _)| session.memory)
        .filter(|memory| memory.contains(request_id))
        .ok_or_else(|| "记忆确认卡已失效".to_owned())
}

#[tauri::command]
pub fn memory_session_override_enabled(
    policies: tauri::State<'_, crate::policy_registry::PolicyRegistry>,
    session_id: String,
    request_id: String,
) -> Result<bool, String> {
    Ok(memory_card(&policies, &session_id, &request_id)?.session_override_enabled())
}

#[tauri::command]
pub fn memory_set_session_override(
    policies: tauri::State<'_, crate::policy_registry::PolicyRegistry>,
    session_id: String,
    request_id: String,
    enabled: bool,
) -> Result<(), String> {
    memory_card(&policies, &session_id, &request_id)?.set_session_override(enabled);
    Ok(())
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
