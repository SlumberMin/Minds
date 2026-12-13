//! L5 turn context (architecture §5.1): before a prompt reaches the runtime,
//! retrieve memory hits for the session's workspace (project scope never
//! crosses workspaces, OWASP LLM08) plus global ones, and compile them under
//! a strict budget with source tags (OWASP LLM01). Best effort: any failure
//! leaves the prompt unchanged.

use minds_context_compiler::budget;
use minds_context_compiler::{CompileRequest, Layer, compile};
use minds_memory::{MemoryStore, Scope};
use tauri::Manager;

const HITS: usize = 6;

fn hits(store: &MemoryStore, scope: &Scope, query: &str) -> Vec<String> {
    store
        .search(query, scope, HITS)
        .map(|hits| {
            hits.into_iter()
                .map(|hit| format!("- {}: {}", hit.memory.title, hit.memory.body.trim()))
                .collect()
        })
        .unwrap_or_default()
}

/// Compile only the remaining host budget. Search on the unmodified user text.
pub fn compile_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    workspace_id: Option<String>,
    workspace_root: Option<std::path::PathBuf>,
    text: &str,
    budget: usize,
) -> Option<minds_context_compiler::CompiledContext> {
    if budget == 0 {
        return None;
    }
    let base = app.path().app_data_dir().ok()?;
    let store = MemoryStore::new(minds_memory::default_memory_root(&base));
    let mut layers = Vec::new();
    if let Some(map) = workspace_root
        .as_deref()
        .and_then(crate::repo_map_cache::get_or_spawn)
    {
        layers.push(Layer::in_module(
            "repo-map",
            "repo-map",
            map.lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string)
                .collect(),
        ));
    }
    if let Some(id) = workspace_id {
        layers.push(Layer::in_module(
            "memory:project",
            "memory:project",
            hits(&store, &Scope::Project(id), text),
        ));
    }
    layers.push(Layer::in_module(
        "memory:global",
        "memory:global",
        hits(&store, &Scope::Global, text),
    ));
    let compiled = compile(&CompileRequest {
        layers,
        budget,
        modules: Some(budget::default_modules()),
    });
    Some(compiled)
}
