//! Tool management commands: list, search, execute, permissions, and audit.
//!
//! These commands bridge the frontend tools feature to the MTS backend.
//! Tools are managed through a global MtsState (ToolRegistry + RoutingExecutor
//! + ToolPermissionManager) stored in Tauri's managed state.

use std::sync::Mutex;

use serde_json::Value;
use tauri::{Manager, State};

use minds_tool_system::{ExecutionContext, ToolExecutor, ToolManifest};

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

/// Serialize a ToolManifest for the frontend (full manifest).
fn manifest_to_value(tool: &ToolManifest) -> Value {
	serde_json::to_value(tool).unwrap_or(Value::Null)
}

/// List all registered tools.
#[tauri::command]
pub fn list_tools(mts: State<'_, Mutex<MtsState>>) -> Result<Vec<Value>, String> {
	let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
	Ok(state.registry.all().iter().map(|t| manifest_to_value(t)).collect())
}

/// Get a single tool by ID.
#[tauri::command]
pub fn get_tool(id: String, mts: State<'_, Mutex<MtsState>>) -> Result<Option<Value>, String> {
	let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
	Ok(state.registry.get(&id).map(|t| manifest_to_value(t)))
}

/// Search tools by name/description.
#[tauri::command]
pub fn search_tools(query: String, mts: State<'_, Mutex<MtsState>>) -> Result<Vec<Value>, String> {
	let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
	Ok(state.registry.search(&query).iter().map(|t| manifest_to_value(t)).collect())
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
pub fn list_tool_permissions(mts: State<'_, Mutex<MtsState>>) -> Result<Vec<ToolPermissionRecord>, String> {
	let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;
	let perms = state.permissions.lock().map_err(|e| format!("锁失败：{e}"))?;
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
	let mut perms = state.permissions.lock().map_err(|e| format!("锁失败：{e}"))?;
	perms.add_rule(minds_tool_system::ToolRule {
		pattern: tool_id,
		decision: rule_decision,
		reason,
	});
	Ok(())
}

/// Execute a tool with the given arguments.
#[tauri::command]
pub async fn execute_tool(
	tool_id: String,
	args: Value,
	mts: State<'_, Mutex<MtsState>>,
) -> Result<Value, String> {
	let state = mts.lock().map_err(|e| format!("锁失败：{e}"))?;

	let tool = state
		.registry
		.get(&tool_id)
		.ok_or_else(|| format!("工具未找到：{tool_id}"))?
		.clone();

	let ctx = ExecutionContext::new(format!("tool-{tool_id}"));
	let tool_result = state
		.executor
		.execute(&tool, args, &ctx)
		.map_err(|e| format!("执行失败：{e}"))?;

	Ok(serde_json::to_value(&tool_result).unwrap_or(Value::Null))
}
