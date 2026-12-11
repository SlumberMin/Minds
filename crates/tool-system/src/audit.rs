//! Audit log — persistent record of every tool execution.
//!
//! Every tool call is recorded with its arguments (hashed, never raw), result
//! status, and timing. The audit log survives app restarts and provides a
//! complete history for debugging, compliance, and the Tool Execution History
//! UI. Inspired by Windows MCP Server's hash-chained audit log.

use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A single audit entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    /// Unique entry id.
    pub id: i64,
    /// When the tool was called.
    pub timestamp: DateTime<Utc>,
    /// Session that invoked the tool.
    pub session_id: String,
    /// Tool that was called.
    pub tool_id: String,
    /// SHA-256 hash of the arguments (never raw values).
    pub args_hash: String,
    /// Outcome status.
    pub status: AuditStatus,
    /// Execution duration in milliseconds.
    pub duration_ms: u64,
    /// Optional error code if failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// The outcome of an audited tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditStatus {
    Success,
    Error,
    Cancelled,
    TimedOut,
    Denied,
}

/// Filter for querying audit entries.
#[derive(Debug, Clone, Default)]
pub struct AuditFilter {
    pub session_id: Option<String>,
    pub tool_id: Option<String>,
    pub status: Option<AuditStatus>,
    pub limit: Option<usize>,
}

/// Persistent audit log backed by SQLite.
pub struct AuditLog {
    db: Connection,
}

impl AuditLog {
    /// Open or create an audit log at the given path.
    pub fn open(path: &Path) -> Result<Self, AuditError> {
        let db = Connection::open(path).map_err(|e| AuditError::Database(e.to_string()))?;

        db.execute_batch(
            "
			PRAGMA journal_mode = WAL;
			PRAGMA synchronous = NORMAL;

			CREATE TABLE IF NOT EXISTS audit_log (
				id INTEGER PRIMARY KEY AUTOINCREMENT,
				timestamp TEXT NOT NULL,
				session_id TEXT NOT NULL,
				tool_id TEXT NOT NULL,
				args_hash TEXT NOT NULL,
				status TEXT NOT NULL,
				duration_ms INTEGER NOT NULL,
				error_code TEXT
			);

			CREATE INDEX IF NOT EXISTS idx_audit_session ON audit_log(session_id);
			CREATE INDEX IF NOT EXISTS idx_audit_tool ON audit_log(tool_id);
			CREATE INDEX IF NOT EXISTS idx_audit_timestamp ON audit_log(timestamp);
			",
        )
        .map_err(|e| AuditError::Database(e.to_string()))?;

        Ok(Self { db })
    }

    /// Record a tool execution.
    pub fn record(&self, entry: &AuditEntryRef) -> Result<i64, AuditError> {
        self.db
			.execute(
				"INSERT INTO audit_log (timestamp, session_id, tool_id, args_hash, status, duration_ms, error_code)
				 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
				params![
					entry.timestamp.to_rfc3339(),
					entry.session_id,
					entry.tool_id,
					entry.args_hash,
					serde_json::to_string(&entry.status).unwrap(),
					entry.duration_ms as i64,
					entry.error_code,
				],
			)
			.map_err(|e| AuditError::Database(e.to_string()))?;

        Ok(self.db.last_insert_rowid())
    }

    /// Query audit entries matching the filter.
    pub fn query(&self, filter: &AuditFilter) -> Result<Vec<AuditEntry>, AuditError> {
        let mut sql = "SELECT id, timestamp, session_id, tool_id, args_hash, status, duration_ms, error_code FROM audit_log WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if let Some(session_id) = &filter.session_id {
            sql.push_str(" AND session_id = ?");
            params_vec.push(Box::new(session_id.clone()));
        }
        if let Some(tool_id) = &filter.tool_id {
            sql.push_str(" AND tool_id = ?");
            params_vec.push(Box::new(tool_id.clone()));
        }
        if let Some(status) = &filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(serde_json::to_string(status).unwrap()));
        }

        sql.push_str(" ORDER BY timestamp DESC");

        if let Some(limit) = filter.limit {
            sql.push_str(&format!(" LIMIT {limit}"));
        } else {
            sql.push_str(" LIMIT 1000");
        }

        let params_refs: Vec<&dyn rusqlite::types::ToSql> =
            params_vec.iter().map(|p| p.as_ref()).collect();

        let mut stmt = self
            .db
            .prepare(&sql)
            .map_err(|e| AuditError::Database(e.to_string()))?;

        let entries = stmt
            .query_map(params_refs.as_slice(), |row| {
                let timestamp_str: String = row.get(1)?;
                Ok(AuditEntry {
                    id: row.get(0)?,
                    timestamp: DateTime::parse_from_rfc3339(&timestamp_str)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    session_id: row.get(2)?,
                    tool_id: row.get(3)?,
                    args_hash: row.get(4)?,
                    status: serde_json::from_str(&row.get::<_, String>(5)?)
                        .unwrap_or(AuditStatus::Error),
                    duration_ms: row.get::<_, i64>(6)? as u64,
                    error_code: row.get(7)?,
                })
            })
            .map_err(|e| AuditError::Database(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AuditError::Database(e.to_string()))?;

        Ok(entries)
    }

    /// Remove entries older than the given limit, keeping the most recent.
    pub fn trim(&self, keep: usize) -> Result<usize, AuditError> {
        let count: i64 = self
            .db
            .query_row("SELECT COUNT(*) FROM audit_log", [], |row| row.get(0))
            .map_err(|e| AuditError::Database(e.to_string()))?;

        if count <= keep as i64 {
            return Ok(0);
        }

        let removed = self
			.db
			.execute(
				"DELETE FROM audit_log WHERE id NOT IN (SELECT id FROM audit_log ORDER BY timestamp DESC LIMIT ?1)",
				params![keep as i64],
			)
			.map_err(|e| AuditError::Database(e.to_string()))?;

        Ok(removed)
    }

    /// Total number of entries.
    pub fn count(&self) -> Result<usize, AuditError> {
        self.db
            .query_row("SELECT COUNT(*) FROM audit_log", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|n| n as usize)
            .map_err(|e| AuditError::Database(e.to_string()))
    }
}

/// Reference type for creating audit entries (without the auto-generated id).
pub struct AuditEntryRef {
    pub session_id: String,
    pub tool_id: String,
    pub args_hash: String,
    pub status: AuditStatus,
    pub duration_ms: u64,
    pub error_code: Option<String>,
    pub timestamp: DateTime<Utc>,
}

/// Hash arguments for audit storage (never store raw values).
pub fn hash_args(args: &serde_json::Value) -> String {
    let canonical = serde_json::to_string(args).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Audit log errors.
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    #[error("database error: {0}")]
    Database(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_log() -> (AuditLog, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.db");
        (AuditLog::open(&path).unwrap(), dir)
    }

    #[test]
    fn record_and_query() {
        let (log, _dir) = temp_log();

        let entry = AuditEntryRef {
            session_id: "session-1".into(),
            tool_id: "screenshot".into(),
            args_hash: hash_args(&serde_json::json!({"format": "png"})),
            status: AuditStatus::Success,
            duration_ms: 150,
            error_code: None,
            timestamp: Utc::now(),
        };

        let id = log.record(&entry).unwrap();
        assert!(id > 0);

        let results = log.query(&AuditFilter::default()).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tool_id, "screenshot");
    }

    #[test]
    fn query_by_session() {
        let (log, _dir) = temp_log();

        for i in 0..3 {
            let entry = AuditEntryRef {
                session_id: format!("session-{i}"),
                tool_id: "test".into(),
                args_hash: "abc".into(),
                status: AuditStatus::Success,
                duration_ms: 10,
                error_code: None,
                timestamp: Utc::now(),
            };
            log.record(&entry).unwrap();
        }

        let filter = AuditFilter {
            session_id: Some("session-1".into()),
            ..Default::default()
        };
        let results = log.query(&filter).unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn trim_keeps_recent() {
        let (log, _dir) = temp_log();

        for i in 0..10 {
            let entry = AuditEntryRef {
                session_id: "s".into(),
                tool_id: format!("tool-{i}"),
                args_hash: "x".into(),
                status: AuditStatus::Success,
                duration_ms: 1,
                error_code: None,
                timestamp: Utc::now(),
            };
            log.record(&entry).unwrap();
        }

        assert_eq!(log.count().unwrap(), 10);
        let removed = log.trim(5).unwrap();
        assert_eq!(removed, 5);
        assert_eq!(log.count().unwrap(), 5);
    }

    #[test]
    fn hash_args_is_deterministic() {
        let args = serde_json::json!({"path": "/test", "count": 5});
        let hash1 = hash_args(&args);
        let hash2 = hash_args(&args);
        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 64); // SHA-256 hex
    }
}
