//! Serializable records shared by the tools commands.

use minds_tool_system::{AuditEntry, AuditStatus, RuleDecision};

/// Tool execution record from the audit log.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolExecutionRecord {
    pub id: String,
    pub timestamp: String,
    pub session_id: String,
    pub tool_id: String,
    pub args_hash: String,
    pub status: AuditStatus,
    pub duration_ms: u64,
    pub error_code: Option<String>,
}

/// Tool permission rule.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPermissionRecord {
    pub tool_id: String,
    pub decision: RuleDecision,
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

impl From<AuditEntry> for ToolExecutionRecord {
    fn from(entry: AuditEntry) -> Self {
        Self {
            id: entry.id.to_string(),
            timestamp: entry.timestamp.to_rfc3339(),
            session_id: entry.session_id,
            tool_id: entry.tool_id,
            args_hash: entry.args_hash,
            status: entry.status,
            duration_ms: entry.duration_ms,
            error_code: entry.error_code,
        }
    }
}
