//! Tool management commands: list, search, execute, permissions, and audit.
//!
//! These commands bridge the frontend tools feature to the MTS backend.
//! Tools are managed through a global ToolRegistry + RoutingExecutor stored
//! in Tauri's managed state.

use tauri::Manager;

use minds_tool_system::{
	ToolManifest, ToolRegistry, ToolResult,
};

/// Tool summary for the list view.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSummary {
	pub id: String,
	pub name: String,
	pub description: String,
	pub version: String,
	pub category: String,
	pub pack_id: Option<String>,
	pub read_only: bool,
	pub destructive: bool,
}

impl From<&ToolManifest> for ToolSummary {
	fn from(tool: &ToolManifest) -> Self {
		Self {
			id: tool.id.clone(),
			name: tool.name.clone(),
			description: tool.description.clone(),
			version: tool.version.clone(),
			category: serde_json::to_string(&tool.category).unwrap_or_default().trim_matches('"').to_string(),
			pack_id: tool.pack_id.clone(),
			read_only: tool.annotations.read_only_hint,
			destructive: tool.annotations.destructive_hint,
		}
	}
}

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

/// List all registered tools.
#[tauri::command]
pub fn list_tools() -> Vec<ToolSummary> {
	// TODO: Access ToolRegistry from Tauri managed state
	// For now, return empty list until registry is wired into app state
	Vec::new()
}

/// Get a single tool by ID.
#[tauri::command]
pub fn get_tool(id: String) -> Option<ToolSummary> {
	// TODO: Access ToolRegistry from managed state
	None
}

/// Search tools by name/description.
#[tauri::command]
pub fn search_tools(query: String) -> Vec<ToolSummary> {
	// TODO: Access ToolRegistry from managed state
	Vec::new()
}

/// List recent tool executions from the audit log.
#[tauri::command]
pub fn list_tool_executions(app: tauri::AppHandle, limit: Option<usize>) -> Result<Vec<ToolExecutionRecord>, String> {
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
			status: serde_json::to_string(&entry.status).unwrap_or_default().trim_matches('"').to_string(),
			duration_ms: entry.duration_ms,
			error_code: entry.error_code,
		})
		.collect())
}

/// List tool permission rules.
#[tauri::command]
pub fn list_tool_permissions() -> Vec<ToolPermissionRecord> {
	// TODO: Access ToolPermissionManager from managed state
	Vec::new()
}

/// Set a permission rule for a tool.
#[tauri::command]
pub fn set_tool_permission(
	tool_id: String,
	decision: String,
	reason: Option<String>,
) -> Result<(), String> {
	// TODO: Access ToolPermissionManager from managed state
	Ok(())
}

/// Execute a tool with the given arguments.
#[tauri::command]
pub async fn execute_tool(
	tool_id: String,
	args: serde_json::Value,
) -> Result<serde_json::Value, String> {
	// TODO: Access RoutingExecutor from managed state
	// For now, return an error indicating the executor is not wired up
	Err("工具执行器尚未接入".to_string())
}
