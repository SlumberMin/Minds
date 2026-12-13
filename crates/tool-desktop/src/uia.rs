//! UI Automation tools — interact with Windows UI elements.

use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// ui_tree tool manifest.
pub fn ui_tree_manifest() -> ToolManifest {
    ToolManifest {
        id: "ui_tree".into(),
        name: "ui_tree".into(),
        description: "Get the UI element tree starting from the root or a specific window. \
			Returns element names, control types, and automation IDs."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "max_depth": {
                    "type": "integer",
                    "description": "Maximum tree depth to traverse (default: 3)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "ui_tree".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 30_000,
            ..Default::default()
        },
    }
}

/// ui_find tool manifest.
pub fn ui_find_manifest() -> ToolManifest {
    ToolManifest {
        id: "ui_find".into(),
        name: "ui_find".into(),
        description: "Find a UI element by name, automation ID, or control type. \
			Returns the element's handle and properties."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Element name to search for"
                },
                "automation_id": {
                    "type": "string",
                    "description": "Automation ID to search for"
                },
                "control_type": {
                    "type": "string",
                    "description": "Control type (Button, Edit, Text, etc.)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "ui_find".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 15_000,
            ..Default::default()
        },
    }
}

/// ui_click tool manifest.
pub fn ui_click_manifest() -> ToolManifest {
    ToolManifest {
        id: "ui_click".into(),
        name: "ui_click".into(),
        description: "Click or invoke a UI element identified by name or automation ID.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Element name to click"
                },
                "automation_id": {
                    "type": "string",
                    "description": "Automation ID to click"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "ui_click".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 10_000,
            ..Default::default()
        },
    }
}

/// ui_type tool manifest.
pub fn ui_type_manifest() -> ToolManifest {
    ToolManifest {
        id: "ui_type".into(),
        name: "ui_type".into(),
        description: "Type text into a UI element (text field, edit box) identified by name \
			or automation ID."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Element name to type into"
                },
                "automation_id": {
                    "type": "string",
                    "description": "Automation ID to type into"
                },
                "text": {
                    "type": "string",
                    "description": "Text to type"
                }
            },
            "required": ["text"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "ui_type".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 10_000,
            ..Default::default()
        },
    }
}

/// ui_get_value tool manifest.
pub fn ui_get_value_manifest() -> ToolManifest {
    ToolManifest {
        id: "ui_get_value".into(),
        name: "ui_get_value".into(),
        description: "Get the value or text content of a UI element.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Element name"
                },
                "automation_id": {
                    "type": "string",
                    "description": "Automation ID"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "ui_get_value".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 10_000,
            ..Default::default()
        },
    }
}

#[cfg(windows)]
mod win32;

#[cfg(not(windows))]
mod win32 {
    use super::*;

    pub fn ui_tree_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn ui_find_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn ui_click_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn ui_type_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn ui_get_value_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }
}

pub use win32::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_tree_manifest_is_valid() {
        let manifest = ui_tree_manifest();
        assert_eq!(manifest.id, "ui_tree");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn ui_find_manifest_is_valid() {
        let manifest = ui_find_manifest();
        assert_eq!(manifest.id, "ui_find");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn ui_click_manifest_is_valid() {
        let manifest = ui_click_manifest();
        assert_eq!(manifest.id, "ui_click");
        assert!(manifest.annotations.destructive_hint);
    }

    #[test]
    fn ui_type_manifest_is_valid() {
        let manifest = ui_type_manifest();
        assert_eq!(manifest.id, "ui_type");
        assert!(manifest.annotations.destructive_hint);
    }

    #[test]
    fn ui_get_value_manifest_is_valid() {
        let manifest = ui_get_value_manifest();
        assert_eq!(manifest.id, "ui_get_value");
        assert!(manifest.annotations.read_only_hint);
    }
}
