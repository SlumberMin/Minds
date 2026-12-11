//! Tool management commands: list, search, execute, permissions, audit, MCP
//! discovery, recipe execution, hot-reload, docs generation, and export.
//!
//! These commands bridge the frontend tools feature to the MTS backend.

use std::sync::Mutex;

use serde_json::Value;
use tauri::{Manager, State};

use minds_tool_system::{
    AuditEntryRef, AuditStatus, CallContext, ExecutionContext, GatewayOutcome, McpClient, Recipe,
    RecipeExecutor, StdioMcpClient, ToolBundle, ToolManifest, export_tools, generate_docs,
    generate_tool_doc, hash_args, reload_recipes,
};

use crate::tool_system::MtsState;

/// Tool execution record from the audit log.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolExecutionRecord {
    pub id: i64,
    pub timestamp: String,
    pub session_id: String,
    pub tool_id: String,
    pub args_hash: String,
    pub status: String,
    pub duration_ms: u64,
    pub error_code: Option<String>,
}

/// Tool permission rule.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPermissionRecord {
    pub tool_id: String,
    pub decision: String,
    pub reason: Option<String>,
}

/// Recipe summary for the list view.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub step_count: usize,
}

fn manifest_to_value(tool: &ToolManifest) -> Value {
    serde_json::to_value(tool).unwrap_or(Value::Null)
}

/// List all registered tools.
#[tauri::command]
pub fn list_tools(mts: State<'_, Mutex<MtsState>>) -> Result<Vec<Value>, String> {
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(registry
        .all()
        .iter()
        .map(|t| manifest_to_value(t))
        .collect())
}

/// Get a single tool by ID.
#[tauri::command]
pub fn get_tool(id: String, mts: State<'_, Mutex<MtsState>>) -> Result<Option<Value>, String> {
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(registry.get(&id).map(manifest_to_value))
}

/// Search tools by name/description.
#[tauri::command]
pub fn search_tools(query: String, mts: State<'_, Mutex<MtsState>>) -> Result<Vec<Value>, String> {
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(registry
        .search(&query)
        .iter()
        .map(|t| manifest_to_value(t))
        .collect())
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
        limit: Some(limit.unwrap_or(100)),
        ..Default::default()
    };

    let entries = log.query(&filter).map_err(|e| format!("查询失败：{e}"))?;

    Ok(entries
        .into_iter()
        .map(|entry| ToolExecutionRecord {
            id: entry.id,
            timestamp: entry.timestamp.to_rfc3339(),
            session_id: entry.session_id,
            tool_id: entry.tool_id,
            args_hash: entry.args_hash,
            status: serde_json::to_string(&entry.status)
                .unwrap_or_default()
                .trim_matches('"')
                .to_string(),
            duration_ms: entry.duration_ms,
            error_code: entry.error_code,
        })
        .collect())
}

/// List tool permission rules.
#[tauri::command]
pub fn list_tool_permissions(
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Vec<ToolPermissionRecord>, String> {
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let perms = state
        .gateway
        .0
        .permissions()
        .read()
        .map_err(|e| format!("锁失败：{e}"))?;
    Ok(perms
        .rules()
        .iter()
        .map(|rule| ToolPermissionRecord {
            tool_id: rule.pattern.clone(),
            decision: serde_json::to_string(&rule.decision)
                .unwrap_or_default()
                .trim_matches('"')
                .to_string(),
            reason: rule.reason.clone(),
        })
        .collect())
}

/// Set a permission rule for a tool.
#[tauri::command]
pub fn set_tool_permission(
    tool_id: String,
    decision: String,
    reason: Option<String>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<(), String> {
    let rule_decision = match decision.as_str() {
        "allow" => minds_tool_system::RuleDecision::Allow,
        "deny" => minds_tool_system::RuleDecision::Deny,
        "ask" => minds_tool_system::RuleDecision::Ask,
        other => return Err(format!("未知权限决策：{other}")),
    };

    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let mut perms = state
        .gateway
        .0
        .permissions()
        .write()
        .map_err(|e| format!("锁失败：{e}"))?;
    perms.add_rule(minds_tool_system::ToolRule {
        pattern: tool_id,
        decision: rule_decision,
        reason,
    });
    Ok(())
}

/// Execute a tool with the given arguments, recording the result in the audit log.
#[tauri::command]
pub async fn execute_tool(
    tool_id: String,
    args: Value,
    app: tauri::AppHandle,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Value, String> {
    let tool_result_value = {
        // Same entry point as the agent's HostTool calls (ADR-0017): schema,
        // permission and timeout are judged by the gateway, and a refused call
        // never reaches the executor.
        let gateway = {
            let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
            std::sync::Arc::clone(&state.gateway.0)
        };
        let ctx = CallContext::manual(format!("tool-{tool_id}"));
        let start = std::time::Instant::now();
        let result = gateway.invoke(&tool_id, args.clone(), &ctx);
        let duration_ms = start.elapsed().as_millis() as u64;

        let (status, error_code, result_value) = match result {
            Ok(outcome) => {
                let st = match &outcome {
                    GatewayOutcome::Completed(tr) if tr.is_success() => AuditStatus::Success,
                    GatewayOutcome::Denied { .. } => AuditStatus::Denied,
                    _ => AuditStatus::Error,
                };
                let code = match &outcome {
                    GatewayOutcome::Denied { .. } => Some("permission_denied".to_string()),
                    GatewayOutcome::Invalid(_) => Some("invalid_args".to_string()),
                    GatewayOutcome::Completed(_) => None,
                };
                let val = serde_json::to_value(outcome.into_result()).unwrap_or(Value::Null);
                (st, code, val)
            }
            Err(minds_tool_system::ToolError::NotFound(id)) => {
                return Err(format!("工具未找到：{id}"));
            }
            Err(e) => {
                let st = match e {
                    minds_tool_system::ToolError::Cancelled => AuditStatus::Cancelled,
                    minds_tool_system::ToolError::TimedOut(_) => AuditStatus::TimedOut,
                    minds_tool_system::ToolError::PermissionDenied(_) => AuditStatus::Denied,
                    _ => AuditStatus::Error,
                };
                (st, Some(format!("{e}")), Value::Null)
            }
        };

        // Record in audit log (best-effort).
        if let Ok(db_path) = app.path().app_data_dir().map(|d| d.join("audit.db"))
            && let Ok(log) = minds_tool_system::AuditLog::open(&db_path)
        {
            let entry = AuditEntryRef {
                session_id: format!("tool-{tool_id}"),
                tool_id: tool_id.clone(),
                args_hash: hash_args(&args),
                status,
                duration_ms,
                error_code,
                timestamp: chrono::Utc::now(),
            };
            let _ = log.record(&entry);
        }

        result_value
    };

    Ok(tool_result_value)
}

/// Discover tools from configured MCP servers.
///
/// Reads the MCP config snapshot, spawns a StdioMcpClient for each enabled
/// stdio server, discovers tools, and registers them in the tool registry.
#[tauri::command]
pub async fn discover_mcp_tools(
    app: tauri::AppHandle,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<usize, String> {
    let snapshot = commands_mcp_snapshot(&app)?;
    let servers = snapshot
        .get("servers")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();

    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let mut total = 0;

    for server in &servers {
        let name = server.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let enabled = server
            .get("enabled")
            .and_then(|e| e.as_bool())
            .unwrap_or(true);
        let transport = server
            .get("transport")
            .and_then(|t| t.as_str())
            .unwrap_or("stdio");

        if !enabled || transport != "stdio" {
            continue;
        }

        let command = server.get("target").and_then(|t| t.as_str()).unwrap_or("");
        if command.is_empty() {
            continue;
        }

        let client = match StdioMcpClient::spawn(name, command, &[]) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let _tools = match client.list_tools() {
            Ok(t) => t,
            Err(_) => continue,
        };

        {
            let mut mcp = state.mcp.lock().map_err(|e| format!("锁失败：{e}"))?;
            mcp.register_client(std::sync::Arc::new(client));
            let discovered = mcp.discover_tools().unwrap_or_default();
            total += discovered.len();

            let mut registry = state
                .gateway
                .0
                .registry()
                .lock()
                .map_err(|e| format!("锁失败：{e}"))?;
            for tool in discovered {
                registry.register(tool);
            }
        }
    }

    Ok(total)
}

/// Read the MCP config snapshot via the existing mcp command module.
fn commands_mcp_snapshot(app: &tauri::AppHandle) -> Result<Value, String> {
    let config_dir = app
        .path()
        .home_dir()
        .map(|h| h.join(".omp").join("agent"))
        .map_err(|e| format!("无法获取主目录：{e}"))?;
    let mcp_path = config_dir.join("mcp.json");
    if !mcp_path.exists() {
        return Ok(serde_json::json!({"servers": []}));
    }
    let content =
        std::fs::read_to_string(&mcp_path).map_err(|e| format!("读取 MCP 配置失败：{e}"))?;
    serde_json::from_str(&content).map_err(|e| format!("解析 MCP 配置失败：{e}"))
}

/// List available recipes from a directory.
#[tauri::command]
pub fn list_recipes(path: Option<String>) -> Result<Vec<RecipeSummary>, String> {
    let dir = path
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("recipes"));

    if !dir.exists() {
        return Ok(Vec::new());
    }

    let recipes = Recipe::load_dir(&dir).map_err(|e| format!("加载配方失败：{e}"))?;
    Ok(recipes
        .into_iter()
        .map(|r| RecipeSummary {
            id: r.id,
            name: r.name,
            description: r.description,
            version: r.version,
            step_count: r.steps.len(),
        })
        .collect())
}

/// Execute a recipe from a YAML file.
#[tauri::command]
pub async fn execute_recipe(
    path: String,
    inputs: Value,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<Value, String> {
    let recipe = Recipe::from_yaml_file(&std::path::PathBuf::from(&path))
        .map_err(|e| format!("加载配方失败：{e}"))?;

    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;

    let input_map: std::collections::HashMap<String, Value> = match inputs {
        Value::Object(map) => map.into_iter().collect(),
        _ => std::collections::HashMap::new(),
    };

    let exec_ctx = ExecutionContext::new(format!("recipe-{}", recipe.id));
    let executor = RecipeExecutor::new(&registry, state.gateway.0.executor().as_ref());
    let result = executor
        .execute(&recipe, input_map, &exec_ctx)
        .map_err(|e| format!("执行配方失败：{e}"))?;

    Ok(serde_json::to_value(&result).unwrap_or(Value::Null))
}

/// Reload tools from a directory (hot-reload support).
#[tauri::command]
pub fn reload_tools(
    recipes_path: Option<String>,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<usize, String> {
    let dir = recipes_path
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("recipes"));

    let recipes = reload_recipes(&dir)?;
    let count = recipes.len();

    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let mut registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;

    for recipe in recipes {
        let manifest = minds_tool_system::recipe::recipe_to_manifest(&recipe);
        registry.register(manifest);
    }

    Ok(count)
}

/// Generate markdown documentation for a tool.
#[tauri::command]
pub fn generate_tool_documentation(
    tool_id: String,
    mts: State<'_, Mutex<MtsState>>,
) -> Result<String, String> {
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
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
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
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
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    let perms = state
        .gateway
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

    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let mut registry = state
        .gateway
        .0
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?;
    let mut perms = state
        .gateway
        .0
        .permissions()
        .write()
        .map_err(|e| format!("锁失败：{e}"))?;

    let count = bundle.tools.len();

    for tool in bundle.tools {
        registry.register(tool);
    }

    for rule in bundle.permissions {
        perms.add_rule(rule);
    }

    Ok(count)
}

/// Get tool dependency graph as JSON.
#[tauri::command]
pub fn get_tool_dependency_graph(mts: State<'_, Mutex<MtsState>>) -> Result<Value, String> {
    let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
    let registry = state
        .gateway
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
