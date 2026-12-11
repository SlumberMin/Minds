//! Window tools — list windows, get active window, display info.

use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
	ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// list_windows tool manifest.
pub fn list_windows_manifest() -> ToolManifest {
	ToolManifest {
		id: "list_windows".into(),
		name: "list_windows".into(),
		description: "List all visible windows with their titles, handles, and positions."
			.into(),
		version: "0.1.0".into(),
		category: ToolCategory::Desktop,
		pack_id: Some("desktop".into()),
		input_schema: json!({
			"type": "object",
			"properties": {
				"include_hidden": {
					"type": "boolean",
					"description": "Include hidden windows (default: false)"
				}
			}
		}),
		output_schema: None,
		executor: ExecutorRef::Native {
			function: "list_windows".into(),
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

/// get_active_window tool manifest.
pub fn get_active_window_manifest() -> ToolManifest {
	ToolManifest {
		id: "get_active_window".into(),
		name: "get_active_window".into(),
		description: "Get information about the currently active (focused) window."
			.into(),
		version: "0.1.0".into(),
		category: ToolCategory::Desktop,
		pack_id: Some("desktop".into()),
		input_schema: json!({ "type": "object", "properties": {} }),
		output_schema: None,
		executor: ExecutorRef::Native {
			function: "get_active_window".into(),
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

/// get_display_info tool manifest.
pub fn get_display_info_manifest() -> ToolManifest {
	ToolManifest {
		id: "get_display_info".into(),
		name: "get_display_info".into(),
		description: "Get information about connected displays: resolution, position, and name."
			.into(),
		version: "0.1.0".into(),
		category: ToolCategory::Desktop,
		pack_id: Some("desktop".into()),
		input_schema: json!({ "type": "object", "properties": {} }),
		output_schema: None,
		executor: ExecutorRef::Native {
			function: "get_display_info".into(),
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

/// list_windows implementation (stub — needs Win32 EnumWindows).
pub fn list_windows_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
	Ok(ToolResult::json(
		json!({ "windows": [], "count": 0, "note": "TODO: implement with EnumWindows" }),
		0,
	))
}

/// get_active_window implementation (stub — needs Win32 GetForegroundWindow).
pub fn get_active_window_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
	Ok(ToolResult::json(
		json!({ "active": null, "note": "TODO: implement with GetForegroundWindow" }),
		0,
	))
}

/// get_display_info implementation (stub — needs Win32 EnumDisplayMonitors).
pub fn get_display_info_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
	Ok(ToolResult::json(
		json!({ "displays": [], "count": 0, "note": "TODO: implement with EnumDisplayMonitors" }),
		0,
	))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn list_windows_manifest_is_valid() {
		let manifest = list_windows_manifest();
		assert_eq!(manifest.id, "list_windows");
		assert!(manifest.annotations.read_only_hint);
	}

	#[test]
	fn get_active_window_manifest_is_valid() {
		let manifest = get_active_window_manifest();
		assert_eq!(manifest.id, "get_active_window");
		assert!(manifest.annotations.read_only_hint);
	}

	#[test]
	fn get_display_info_manifest_is_valid() {
		let manifest = get_display_info_manifest();
		assert_eq!(manifest.id, "get_display_info");
		assert!(manifest.annotations.read_only_hint);
	}
}
