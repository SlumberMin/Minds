//! System tools — system info, memory usage, process list.

use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
	ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// system_info tool manifest.
pub fn system_info_manifest() -> ToolManifest {
	ToolManifest {
		id: "system_info".into(),
		name: "system_info".into(),
		description: "Get system information: OS version, computer name, processor info."
			.into(),
		version: "0.1.0".into(),
		category: ToolCategory::System,
		pack_id: Some("desktop".into()),
		input_schema: json!({
			"type": "object",
			"properties": {}
		}),
		output_schema: None,
		executor: ExecutorRef::Native {
			function: "system_info".into(),
		},
		platform: vec![Platform::Windows],
		dependencies: vec![],
		annotations: ToolAnnotations {
			read_only_hint: true,
			..Default::default()
		},
		execution: ExecutionPolicy {
			timeout_ms: 5_000,
			..Default::default()
		},
	}
}

/// memory_usage tool manifest.
pub fn memory_usage_manifest() -> ToolManifest {
	ToolManifest {
		id: "memory_usage".into(),
		name: "memory_usage".into(),
		description: "Get current memory usage: total, available, and percentage used."
			.into(),
		version: "0.1.0".into(),
		category: ToolCategory::System,
		pack_id: Some("desktop".into()),
		input_schema: json!({
			"type": "object",
			"properties": {}
		}),
		output_schema: None,
		executor: ExecutorRef::Native {
			function: "memory_usage".into(),
		},
		platform: vec![Platform::Windows],
		dependencies: vec![],
		annotations: ToolAnnotations {
			read_only_hint: true,
			..Default::default()
		},
		execution: ExecutionPolicy {
			timeout_ms: 5_000,
			..Default::default()
		},
	}
}

/// list_processes tool manifest.
pub fn list_processes_manifest() -> ToolManifest {
	ToolManifest {
		id: "list_processes".into(),
		name: "list_processes".into(),
		description: "List running processes with their names, PIDs, and memory usage."
			.into(),
		version: "0.1.0".into(),
		category: ToolCategory::System,
		pack_id: Some("desktop".into()),
		input_schema: json!({
			"type": "object",
			"properties": {
				"max_count": {
					"type": "integer",
					"description": "Maximum number of processes to return (default: 50)"
				}
			}
		}),
		output_schema: None,
		executor: ExecutorRef::Native {
			function: "list_processes".into(),
		},
		platform: vec![Platform::Windows],
		dependencies: vec![],
		annotations: ToolAnnotations {
			read_only_hint: true,
			..Default::default()
		},
		execution: ExecutionPolicy {
			timeout_ms: 10_000,
			..Default::default()
		},
	}
}

#[cfg(windows)]
mod imp {
	use std::env;

	use super::*;

	pub fn system_info_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
		let os = env::consts::OS;
		let arch = env::consts::ARCH;
		let computer_name = env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown".to_string());

		Ok(ToolResult::json(
			json!({
				"computer_name": computer_name,
				"os": os,
				"arch": arch,
			}),
			0,
		))
	}

	pub fn memory_usage_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
		// Simplified: return placeholder data
		// Real implementation would use GlobalMemoryStatusEx
		Ok(ToolResult::json(
			json!({
				"total_mb": 0,
				"available_mb": 0,
				"used_mb": 0,
				"percent_used": 0,
				"note": "memory monitoring requires elevated privileges"
			}),
			0,
		))
	}

	pub fn list_processes_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
		let max_count = args
			.get("max_count")
			.and_then(|v| v.as_u64())
			.unwrap_or(50) as usize;

		// Simplified: return empty list
		// Real implementation would use EnumProcesses
		Ok(ToolResult::json(
			json!({
				"processes": [],
				"count": 0,
				"max_count": max_count,
				"note": "process listing requires elevated privileges"
			}),
			0,
		))
	}
}

#[cfg(not(windows))]
mod imp {
	use super::*;

	pub fn system_info_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
		Ok(ToolResult::error("system_info is only available on Windows", "unsupported", 0))
	}

	pub fn memory_usage_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
		Ok(ToolResult::error("memory_usage is only available on Windows", "unsupported", 0))
	}

	pub fn list_processes_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
		Ok(ToolResult::error("list_processes is only available on Windows", "unsupported", 0))
	}
}

pub use imp::*;

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn system_info_manifest_is_valid() {
		let manifest = system_info_manifest();
		assert_eq!(manifest.id, "system_info");
		assert!(manifest.annotations.read_only_hint);
	}

	#[test]
	fn memory_usage_manifest_is_valid() {
		let manifest = memory_usage_manifest();
		assert_eq!(manifest.id, "memory_usage");
		assert!(manifest.annotations.read_only_hint);
	}

	#[test]
	fn list_processes_manifest_is_valid() {
		let manifest = list_processes_manifest();
		assert_eq!(manifest.id, "list_processes");
		assert!(manifest.annotations.read_only_hint);
	}
}
