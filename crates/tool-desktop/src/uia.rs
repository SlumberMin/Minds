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
mod win32 {
    use super::*;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
        IUIAutomationTreeWalker, IUIAutomationValuePattern, UIA_InvokePatternId,
        UIA_ValuePatternId,
    };
    use windows::core::BSTR;

    fn init_com() -> Result<(), ToolError> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|e| ToolError::Executor(format!("COM init failed: {e}")))?;
        }
        Ok(())
    }

    fn cleanup_com() {
        unsafe { CoUninitialize() };
    }

    fn get_automation() -> Result<IUIAutomation, ToolError> {
        unsafe {
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| ToolError::Executor(format!("UIAutomation create failed: {e}")))
        }
    }

    fn get_root_element(automation: &IUIAutomation) -> Result<IUIAutomationElement, ToolError> {
        unsafe {
            automation
                .GetRootElement()
                .map_err(|e| ToolError::Executor(format!("GetRootElement failed: {e}")))
        }
    }

    fn bstr_result_to_string(h: windows::core::Result<BSTR>) -> String {
        h.ok().map(|s| s.to_string()).unwrap_or_default()
    }

    fn element_to_json(element: &IUIAutomationElement) -> Value {
        let name = bstr_result_to_string(unsafe { element.CurrentName() });
        let automation_id = bstr_result_to_string(unsafe { element.CurrentAutomationId() });
        let class_name = bstr_result_to_string(unsafe { element.CurrentClassName() });

        let control_type = unsafe { element.CurrentControlType() }
            .ok()
            .map(|ct| ct.0)
            .unwrap_or(0);

        json!({
            "name": name,
            "automation_id": automation_id,
            "control_type": control_type,
            "class_name": class_name
        })
    }

    pub fn ui_tree_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        init_com()?;
        let result = build_ui_tree(args);
        cleanup_com();
        result
    }

    fn build_ui_tree(args: Value) -> Result<ToolResult, ToolError> {
        let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(3) as usize;

        let automation = get_automation()?;
        let root = get_root_element(&automation)?;

        let mut tree = Vec::new();
        let walker = unsafe {
            automation
                .ControlViewWalker()
                .map_err(|e| ToolError::Executor(format!("ControlViewWalker failed: {e}")))?
        };
        collect_children(&walker, &root, 0, max_depth, &mut tree)?;

        Ok(ToolResult::json(
            json!({
                "root": element_to_json(&root),
                "children": tree,
                "depth": max_depth
            }),
            0,
        ))
    }

    fn collect_children(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        depth: usize,
        max_depth: usize,
        results: &mut Vec<Value>,
    ) -> Result<(), ToolError> {
        if depth >= max_depth {
            return Ok(());
        }

        let mut child = unsafe { walker.GetFirstChildElement(parent) }.ok();

        while let Some(elem) = child {
            let mut node = element_to_json(&elem);
            node["depth"] = json!(depth + 1);

            let mut children = Vec::new();
            if depth + 1 < max_depth {
                let _ = collect_children(walker, &elem, depth + 1, max_depth, &mut children);
            }
            node["children_count"] = json!(children.len());

            results.push(node);

            child = unsafe { walker.GetNextSiblingElement(&elem) }.ok();
        }

        Ok(())
    }

    pub fn ui_find_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        init_com()?;
        let result = find_element(args);
        cleanup_com();
        result
    }

    fn find_element(args: Value) -> Result<ToolResult, ToolError> {
        let name = args.get("name").and_then(|v| v.as_str());
        let automation_id = args.get("automation_id").and_then(|v| v.as_str());

        let automation = get_automation()?;
        let root = get_root_element(&automation)?;

        let walker = unsafe {
            automation
                .ControlViewWalker()
                .map_err(|e| ToolError::Executor(format!("ControlViewWalker failed: {e}")))?
        };

        let found = find_recursive(&walker, &root, name, automation_id, 0, 10)?;

        match found {
            Some(elem) => Ok(ToolResult::json(element_to_json(&elem), 0)),
            None => Ok(ToolResult::json(json!({"error": "element not found"}), 0)),
        }
    }

    fn find_recursive(
        walker: &IUIAutomationTreeWalker,
        element: &IUIAutomationElement,
        target_name: Option<&str>,
        target_id: Option<&str>,
        depth: usize,
        max_depth: usize,
    ) -> Result<Option<IUIAutomationElement>, ToolError> {
        if depth >= max_depth {
            return Ok(None);
        }

        let elem_name = bstr_result_to_string(unsafe { element.CurrentName() });
        let elem_id = bstr_result_to_string(unsafe { element.CurrentAutomationId() });

        // Exact name first: a substring match against the whole desktop tree
        // can land on the wrong window/field and invoke it.
        let exact = target_name.is_some_and(|n| !n.is_empty() && elem_name == n)
            || target_id.is_some_and(|id| elem_id == id);

        if exact {
            return Ok(Some(element.clone()));
        }

        let mut child = unsafe { walker.GetFirstChildElement(element) }.ok();

        while let Some(elem) = child {
            if let Some(found) =
                find_recursive(walker, &elem, target_name, target_id, depth + 1, max_depth)?
            {
                return Ok(Some(found));
            }
            child = unsafe { walker.GetNextSiblingElement(&elem) }.ok();
        }

        Ok(None)
    }

    pub fn ui_click_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        init_com()?;
        let result = click_element(args);
        cleanup_com();
        result
    }

    fn click_element(args: Value) -> Result<ToolResult, ToolError> {
        let name = args.get("name").and_then(|v| v.as_str());
        let automation_id = args.get("automation_id").and_then(|v| v.as_str());

        if name.is_none() && automation_id.is_none() {
            return Ok(ToolResult::error(
                "must specify name or automation_id",
                "invalid_args",
                0,
            ));
        }

        let automation = get_automation()?;
        let root = get_root_element(&automation)?;

        let walker = unsafe {
            automation
                .ControlViewWalker()
                .map_err(|e| ToolError::Executor(format!("ControlViewWalker failed: {e}")))?
        };

        let found = find_recursive(&walker, &root, name, automation_id, 0, 10)?;

        match found {
            Some(elem) => {
                let pattern: IUIAutomationInvokePattern = unsafe {
                    elem.GetCurrentPatternAs(UIA_InvokePatternId)
                        .map_err(|e| ToolError::Executor(format!("InvokePattern failed: {e}")))?
                };
                unsafe {
                    pattern
                        .Invoke()
                        .map_err(|e| ToolError::Executor(format!("Invoke failed: {e}")))?;
                }
                Ok(ToolResult::json(json!({"success": true}), 0))
            }
            None => Ok(ToolResult::json(json!({"error": "element not found"}), 0)),
        }
    }

    pub fn ui_type_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        init_com()?;
        let result = type_text(args);
        cleanup_com();
        result
    }

    fn type_text(args: Value) -> Result<ToolResult, ToolError> {
        let name = args.get("name").and_then(|v| v.as_str());
        let automation_id = args.get("automation_id").and_then(|v| v.as_str());
        let text = args.get("text").and_then(|v| v.as_str()).ok_or_else(|| {
            ToolError::ValidationFailed(vec!["missing required argument: text".into()])
        })?;

        if name.is_none() && automation_id.is_none() {
            return Ok(ToolResult::error(
                "must specify name or automation_id",
                "invalid_args",
                0,
            ));
        }

        let automation = get_automation()?;
        let root = get_root_element(&automation)?;

        let walker = unsafe {
            automation
                .ControlViewWalker()
                .map_err(|e| ToolError::Executor(format!("ControlViewWalker failed: {e}")))?
        };

        let found = find_recursive(&walker, &root, name, automation_id, 0, 10)?;

        match found {
            Some(elem) => {
                let pattern: IUIAutomationValuePattern = unsafe {
                    elem.GetCurrentPatternAs(UIA_ValuePatternId)
                        .map_err(|e| ToolError::Executor(format!("ValuePattern failed: {e}")))?
                };
                unsafe {
                    pattern
                        .SetValue(&BSTR::from(text))
                        .map_err(|e| ToolError::Executor(format!("SetValue failed: {e}")))?;
                }
                Ok(ToolResult::json(json!({"success": true}), 0))
            }
            None => Ok(ToolResult::json(json!({"error": "element not found"}), 0)),
        }
    }

    pub fn ui_get_value_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        init_com()?;
        let result = get_element_value(args);
        cleanup_com();
        result
    }

    fn get_element_value(args: Value) -> Result<ToolResult, ToolError> {
        let name = args.get("name").and_then(|v| v.as_str());
        let automation_id = args.get("automation_id").and_then(|v| v.as_str());

        if name.is_none() && automation_id.is_none() {
            return Ok(ToolResult::error(
                "must specify name or automation_id",
                "invalid_args",
                0,
            ));
        }

        let automation = get_automation()?;
        let root = get_root_element(&automation)?;

        let walker = unsafe {
            automation
                .ControlViewWalker()
                .map_err(|e| ToolError::Executor(format!("ControlViewWalker failed: {e}")))?
        };

        let found = find_recursive(&walker, &root, name, automation_id, 0, 10)?;

        match found {
            Some(elem) => {
                let value = match unsafe {
                    elem.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                } {
                    Ok(pattern) => unsafe { pattern.CurrentValue() }
                        .ok()
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                    Err(_) => String::new(),
                };
                let elem_name = bstr_result_to_string(unsafe { elem.CurrentName() });

                Ok(ToolResult::json(
                    json!({
                        "name": elem_name,
                        "value": value
                    }),
                    0,
                ))
            }
            None => Ok(ToolResult::json(json!({"error": "element not found"}), 0)),
        }
    }
}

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
