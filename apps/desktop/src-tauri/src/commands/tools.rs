//! Tool management commands: list, search, execute, permissions, audit, MCP
//! discovery, recipe execution, hot-reload, docs generation, and export.
//!
//! These commands bridge the frontend tools feature to the MTS backend.

mod discovery;
mod recipes;
mod records;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::Value;
use tauri::{Manager, State};

use minds_tool_system::{
    CallContext, RecipeResult, RuleDecision, SharedGateway, ToolBundle, ToolManifest, ToolResult,
    export_tools, generate_docs, generate_tool_doc,
};

use crate::session::SessionManager;
use crate::tool_system::MtsState;

pub use records::{RecipeSummary, ToolExecutionRecord, ToolPermissionRecord};

fn gateway(mts: &Mutex<MtsState>) -> Result<SharedGateway, String> {
    Ok(mts
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?
        .gateway
        .clone())
}

/// List all registered tools.
#[tauri::command]
pub fn list_tools(mts: State<'_, Mutex<MtsState>>) -> Result<Vec<ToolManifest>, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(registry.all().into_iter().cloned().collect())
}

/// Get a single tool by ID.
#[tauri::command]
pub fn get_tool(
    id: String,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Option<ToolManifest>, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(registry.get(&id).cloned())
}

/// Search tools by name/description.
#[tauri::command]
pub fn search_tools(
    query: String,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Vec<ToolManifest>, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(registry.search(&query).into_iter().cloned().collect())
}

/// List recent tool executions from the audit log.
#[tauri::command]
pub fn list_tool_executions(
    app: tauri::AppHandle,
    limit: Option<usize>,
) -> Result<Vec<ToolExecutionRecord>, String> {
    let db_path = app
        .path()
        .app_data_dir()
        .map(|dir| dir.join("audit.db"))
        .map_err(|e| format!("无法获取数据目录：{e}"))?;

    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let log = minds_tool_system::AuditLog::open(&db_path)
        .map_err(|e| format!("无法打开审计日志：{e}"))?;

    let filter = minds_tool_system::audit::AuditFilter {
        limit: Some(limit.unwrap_or(100).clamp(1, 500)),
        ..Default::default()
    };

    let entries = log.query(&filter).map_err(|e| format!("查询失败：{e}"))?;

    Ok(entries.into_iter().map(ToolExecutionRecord::from).collect())
}

/// List tool permission rules.
#[tauri::command]
pub fn list_tool_permissions(
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Vec<ToolPermissionRecord>, String> {
    let gateway = gateway(&mts)?;
    let perms = gateway
        .0
        .permissions()
        .read()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(perms
        .rules()
        .iter()
        .map(|rule| ToolPermissionRecord {
            tool_id: rule.pattern.clone(),
            decision: rule.decision,
            reason: rule.reason.clone(),
        })
        .collect())
}

/// Set a permission rule for a tool.
#[tauri::command]
pub fn set_tool_permission(
    tool_id: String,
    decision: RuleDecision,
    reason: Option<String>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<(), String> {
    if tool_id.trim().is_empty() {
        return Err("工具 ID 不能为空".into());
    }
    let gateway = gateway(&mts)?;
    let mut perms = gateway
        .0
        .permissions()
        .write()
        .map_err(|e| format!("锁失败：{e}"))?;
    perms.add_rule(minds_tool_system::ToolRule {
        pattern: tool_id,
        decision,
        reason,
    });
    Ok(())
}

/// Execute a tool from the tools page.
///
/// Same entry point as the agent's HostTool calls (ADR-0017): schema,
/// permission and timeout are judged by the gateway, a refused call never
/// reaches the executor, and the gateway records the audit row itself (S3),
/// so nothing is recorded here.
#[tauri::command]
pub async fn execute_tool(
    tool_id: String,
    args: serde_json::Map<String, Value>,
    session_id: Option<String>,
    sessions: State<'_, SessionManager>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<ToolResult, String> {
    let gateway = gateway(&mts)?;
    let mut ctx = CallContext::manual(session_id.as_deref().unwrap_or("manual"));
    if let Some(id) = session_id {
        ctx.workspace = recipes::session_workspace(&sessions, &id)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        gateway
            .0
            .invoke(&tool_id, Value::Object(args), &ctx)
            .map(|outcome| outcome.into_result())
            .map_err(|e| format!("工具执行失败：{e}"))
    })
    .await
    .map_err(|e| format!("执行任务失败：{e}"))?
}

#[tauri::command]
pub async fn discover_mcp_tools(mts: State<'_, Mutex<MtsState>>) -> Result<usize, String> {
    let (gateway, mcp) = {
        let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
        (state.gateway.clone(), state.mcp.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let path = minds_runtime_omp::mcp::config_path().ok_or("无法确定用户目录")?;
        discovery::refresh(&path, &gateway.0, &mcp)
    })
    .await
    .map_err(|e| format!("发现任务失败：{e}"))?
}

#[tauri::command]
pub fn list_recipes(
    path: Option<String>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Vec<RecipeSummary>, String> {
    let dir = PathBuf::from(path.as_deref().unwrap_or("recipes"));
    recipes::refresh(&dir, &gateway(&mts)?.0)
}

#[tauri::command]
pub async fn execute_recipe(
    recipe_id: String,
    session_id: String,
    inputs: HashMap<String, Value>,
    sessions: State<'_, SessionManager>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<RecipeResult, String> {
    let gateway = gateway(&mts)?;
    let sessions = sessions.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        recipes::run(&gateway.0, &sessions, &session_id, &recipe_id, inputs)
    })
    .await
    .map_err(|e| format!("执行配方任务失败：{e}"))?
}

#[tauri::command]
pub fn reload_tools(
    recipes_path: Option<String>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<usize, String> {
    list_recipes(recipes_path, mts).map(|recipes| recipes.len())
}

/// Generate markdown documentation for a tool.
#[tauri::command]
pub fn generate_tool_documentation(
    tool_id: String,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<String, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;

    let tool = registry
        .get(&tool_id)
        .ok_or_else(|| format!("工具未找到：{tool_id}"))?;

    Ok(generate_tool_doc(tool))
}

/// Generate documentation for all tools.
#[tauri::command]
pub fn generate_all_documentation(mts: State<'_, Mutex<MtsState>>) -> Result<String, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;

    let tools: Vec<ToolManifest> = registry.all().into_iter().cloned().collect();
    Ok(generate_docs(&tools))
}

/// Export tools to a portable bundle.
#[tauri::command]
pub fn export_tool_bundle(
    tool_ids: Option<Vec<String>>,
    output_path: String,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<String, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    let perms = gateway
        .0
        .permissions()
        .read()
        .map_err(|e| format!("锁失败：{e}"))?;

    let tools: Vec<ToolManifest> = if let Some(ids) = tool_ids {
        ids.iter()
            .filter_map(|id| registry.get(id).cloned())
            .collect()
    } else {
        registry.all().into_iter().cloned().collect()
    };

    let permissions = perms.rules().to_vec();
    drop(registry);
    drop(perms);
    let bundle = export_tools(&tools, &permissions, &[]);

    let path = std::path::PathBuf::from(&output_path);
    bundle.save_to_file(&path)?;

    Ok(format!("已导出 {} 个工具到 {}", tools.len(), output_path))
}

/// Import tools from a bundle file.
#[tauri::command]
pub fn import_tool_bundle(
    input_path: String,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<usize, String> {
    let path = std::path::PathBuf::from(&input_path);
    let bundle = ToolBundle::load_from_file(&path)?;

    let gateway = gateway(&mts)?;
    let mut registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    let count = bundle.tools.len();

    for tool in bundle.tools {
        registry.register(tool);
    }

    // Permission rules carried by a bundle file are deliberately NOT
    // applied: a file must not silently grant itself allow rules. Only the
    // tools register; rules remain whatever the user configured in the UI.
    let _ = &bundle.permissions;

    Ok(count)
}

/// Get tool dependency graph as JSON.
#[tauri::command]
pub fn get_tool_dependency_graph(mts: State<'_, Mutex<MtsState>>) -> Result<Value, String> {
    let gateway = gateway(&mts)?;
    let registry = gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;

    let tools = registry.all();
    let mut nodes = Vec::new();
    let mut edges = Vec::new();

    for tool in &tools {
        nodes.push(serde_json::json!({
            "id": tool.id,
            "name": tool.name,
            "category": tool.category,
        }));

        for dep in &tool.dependencies {
            edges.push(serde_json::json!({
                "from": tool.id,
                "to": dep,
            }));
        }
    }

    Ok(serde_json::json!({
        "nodes": nodes,
        "edges": edges,
    }))
}
