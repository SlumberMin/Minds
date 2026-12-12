//! L5 turn context (architecture §5.1): before a prompt reaches the runtime,
//! retrieve memory hits for the session's workspace (project scope never
//! crosses workspaces, OWASP LLM08) plus global ones, and compile them under
//! a strict budget with source tags (OWASP LLM01). Best effort: any failure
//! leaves the prompt unchanged.

use minds_context_compiler::budget;
use minds_context_compiler::{CompileRequest, Layer, compile};
use minds_memory::{MemoryStore, Scope};
use tauri::Manager;

const BUDGET: usize = 800;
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

/// Returns the prompt with a compiled context block prepended, or the
/// original text when there is nothing to inject.
pub fn with_context<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    workspace_id: Option<String>,
    workspace_root: Option<std::path::PathBuf>,
    text: String,
) -> String {
    let Ok(base) = app.path().app_data_dir() else {
        return text;
    };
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
            hits(&store, &Scope::Project(id), &text),
        ));
    }
    layers.push(Layer::in_module(
        "memory:global",
        "memory:global",
        hits(&store, &Scope::Global, &text),
    ));
    let compiled = compile(&CompileRequest {
        layers,
        budget: BUDGET,
        modules: Some(budget::default_modules()),
    });
    if compiled.text.is_empty() {
        return text;
    }
    crate::logging::info(
        "context",
        &format!("injected {}/{} tokens", compiled.ledger.used, BUDGET),
    );
    format!("{}\n{text}", compiled.text)
}
