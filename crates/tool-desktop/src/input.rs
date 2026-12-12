//! Input tools — keyboard and mouse automation.

use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// key_press tool manifest.
pub fn key_press_manifest() -> ToolManifest {
    ToolManifest {
        id: "key_press".into(),
        name: "key_press".into(),
        description: "Simulate a key press. Supports single keys and key combinations \
			(e.g. 'ctrl+c', 'alt+tab')."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "keys": {
                    "type": "string",
                    "description": "Key or key combination (e.g. 'a', 'ctrl+c', 'alt+tab')"
                }
            },
            "required": ["keys"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "key_press".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 5_000,
            ..Default::default()
        },
    }
}

/// mouse_click tool manifest.
pub fn mouse_click_manifest() -> ToolManifest {
    ToolManifest {
        id: "mouse_click".into(),
        name: "mouse_click".into(),
        description: "Click at a specific screen coordinate or at the current mouse position."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "x": {
                    "type": "integer",
                    "description": "X coordinate (optional, uses current position if omitted)"
                },
                "y": {
                    "type": "integer",
                    "description": "Y coordinate (optional, uses current position if omitted)"
                },
                "button": {
                    "type": "string",
                    "enum": ["left", "right", "middle"],
                    "description": "Mouse button (default: left)"
                },
                "double": {
                    "type": "boolean",
                    "description": "Double click (default: false)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "mouse_click".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 5_000,
            ..Default::default()
        },
    }
}

/// mouse_move tool manifest.
pub fn mouse_move_manifest() -> ToolManifest {
    ToolManifest {
        id: "mouse_move".into(),
        name: "mouse_move".into(),
        description: "Move the mouse cursor to a specific screen coordinate.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "x": {
                    "type": "integer",
                    "description": "X coordinate"
                },
                "y": {
                    "type": "integer",
                    "description": "Y coordinate"
                }
            },
            "required": ["x", "y"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "mouse_move".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 5_000,
            ..Default::default()
        },
    }
}

#[cfg(windows)]
mod win32 {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    fn parse_key(key: &str) -> Option<VIRTUAL_KEY> {
        Some(match key.to_lowercase().as_str() {
            "ctrl" | "control" => VK_CONTROL,
            "alt" => VK_MENU,
            "shift" => VK_SHIFT,
            "win" | "windows" => VK_LWIN,
            "tab" => VK_TAB,
            "enter" | "return" => VK_RETURN,
            "escape" | "esc" => VK_ESCAPE,
            "space" => VK_SPACE,
            "backspace" | "back" => VK_BACK,
            "delete" | "del" => VK_DELETE,
            "insert" | "ins" => VK_INSERT,
            "home" => VK_HOME,
            "end" => VK_END,
            "pageup" | "page_up" => VK_PRIOR,
            "pagedown" | "page_down" => VK_NEXT,
            "up" => VK_UP,
            "down" => VK_DOWN,
            "left" => VK_LEFT,
            "right" => VK_RIGHT,
            "f1" => VK_F1,
            "f2" => VK_F2,
            "f3" => VK_F3,
            "f4" => VK_F4,
            "f5" => VK_F5,
            "f6" => VK_F6,
            "f7" => VK_F7,
            "f8" => VK_F8,
            "f9" => VK_F9,
            "f10" => VK_F10,
            "f11" => VK_F11,
            "f12" => VK_F12,
            "a" => VK_A,
            "b" => VK_B,
            "c" => VK_C,
            "d" => VK_D,
            "e" => VK_E,
            "f" => VK_F,
            "g" => VK_G,
            "h" => VK_H,
            "i" => VK_I,
            "j" => VK_J,
            "k" => VK_K,
            "l" => VK_L,
            "m" => VK_M,
            "n" => VK_N,
            "o" => VK_O,
            "p" => VK_P,
            "q" => VK_Q,
            "r" => VK_R,
            "s" => VK_S,
            "t" => VK_T,
            "u" => VK_U,
            "v" => VK_V,
            "w" => VK_W,
            "x" => VK_X,
            "y" => VK_Y,
            "z" => VK_Z,
            "0" => VK_0,
            "1" => VK_1,
            "2" => VK_2,
            "3" => VK_3,
            "4" => VK_4,
            "5" => VK_5,
            "6" => VK_6,
            "7" => VK_7,
            "8" => VK_8,
            "9" => VK_9,
            _ => return None,
        })
    }

    pub fn key_press_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        let keys_str = args
            .get("keys")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::ValidationFailed(vec!["missing keys".into()]))?;

        let keys: Vec<&str> = keys_str.split('+').collect();
        // Validate every key before pressing any: an unknown name (e.g.
        // "win+r" misparsed) must error, not silently type the fallback key.
        let mut vks = Vec::with_capacity(keys.len());
        for key in &keys {
            match parse_key(key) {
                Some(vk) => vks.push(vk),
                None => {
                    return Err(ToolError::ValidationFailed(vec![format!(
                        "unknown key: {key}"
                    )]));
                }
            }
        }

        unsafe {
            // Press modifier keys
            for vk in &vks[..vks.len().saturating_sub(1)] {
                keybd_event(vk.0 as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
            }

            // Press and release main key
            let main_key = vks[vks.len() - 1];
            keybd_event(main_key.0 as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
            keybd_event(
                main_key.0 as u8,
                0,
                KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY,
                0,
            );

            // Release modifier keys in reverse order
            for vk in vks[..vks.len().saturating_sub(1)].iter().rev() {
                keybd_event(vk.0 as u8, 0, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY, 0);
            }
        }

        Ok(ToolResult::json(json!({"success": true}), 0))
    }

    pub fn mouse_click_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        let x = args.get("x").and_then(|v| v.as_i64()).map(|v| v as i32);
        let y = args.get("y").and_then(|v| v.as_i64()).map(|v| v as i32);
        let button = args
            .get("button")
            .and_then(|v| v.as_str())
            .unwrap_or("left");
        let double = args
            .get("double")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        unsafe {
            // Move to position if specified. MOUSEEVENTF_ABSOLUTE takes
            // normalized 0..=65535 coordinates, not pixels — passing pixels
            // there lands clicks at scaled positions. SetCursorPos is pixels.
            if let (Some(x), Some(y)) = (x, y) {
                let _ = windows::Win32::UI::WindowsAndMessaging::SetCursorPos(x, y);
            }

            let (down_flag, up_flag) = match button {
                "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
                "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
                _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            };

            if double {
                mouse_event(down_flag, 0, 0, 0, 0);
                mouse_event(up_flag, 0, 0, 0, 0);
            }
            mouse_event(down_flag, 0, 0, 0, 0);
            mouse_event(up_flag, 0, 0, 0, 0);
        }

        Ok(ToolResult::json(json!({"success": true}), 0))
    }

    pub fn mouse_move_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        let x = args
            .get("x")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| ToolError::ValidationFailed(vec!["missing x".into()]))?
            as i32;
        let y = args
            .get("y")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| ToolError::ValidationFailed(vec!["missing y".into()]))?
            as i32;

        unsafe {
            mouse_event(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, x, y, 0, 0);
        }

        Ok(ToolResult::json(json!({"success": true}), 0))
    }
}

#[cfg(not(windows))]
mod win32 {
    use super::*;

    pub fn key_press_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn mouse_click_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn mouse_move_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }
}

pub use win32::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_press_manifest_is_valid() {
        let manifest = key_press_manifest();
        assert_eq!(manifest.id, "key_press");
        assert!(manifest.annotations.destructive_hint);
    }

    #[test]
    fn mouse_click_manifest_is_valid() {
        let manifest = mouse_click_manifest();
        assert_eq!(manifest.id, "mouse_click");
        assert!(manifest.annotations.destructive_hint);
    }

    #[test]
    fn mouse_move_manifest_is_valid() {
        let manifest = mouse_move_manifest();
        assert_eq!(manifest.id, "mouse_move");
        assert!(manifest.annotations.destructive_hint);
    }
}
