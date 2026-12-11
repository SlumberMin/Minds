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
        description: "List all visible top-level windows with their title, class name, and handle."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {}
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
        description: "Get the currently active (foreground) window's title, class, and handle."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {}
        }),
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
        input_schema: json!({
            "type": "object",
            "properties": {}
        }),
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

#[cfg(windows)]
mod win32 {
    use super::*;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    pub fn list_windows_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        let mut windows = Vec::new();

        unsafe {
            let _ = EnumWindows(
                Some(enum_windows_proc),
                LPARAM(&mut windows as *mut Vec<Value> as isize),
            );
        }

        Ok(ToolResult::json(
            json!({
                "count": windows.len(),
                "windows": windows
            }),
            0,
        ))
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let windows = unsafe { &mut *(lparam.0 as *mut Vec<Value>) };

        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }

        let mut title = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut title) };
        let title = String::from_utf16_lossy(&title[..len as usize]);

        if title.is_empty() {
            return BOOL(1);
        }

        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };

        windows.push(json!({
            "handle": hwnd.0 as usize,
            "title": title,
            "pid": pid
        }));

        BOOL(1)
    }

    pub fn get_active_window_fn(
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let hwnd = unsafe { GetForegroundWindow() };

        if hwnd.is_invalid() {
            return Ok(ToolResult::json(json!({"error": "no active window"}), 0));
        }

        let mut title = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut title) };
        let title = String::from_utf16_lossy(&title[..len as usize]);

        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }

        Ok(ToolResult::json(
            json!({
                "handle": hwnd.0 as usize,
                "title": title,
                "pid": pid
            }),
            0,
        ))
    }

    pub fn get_display_info_fn(
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let mut displays = Vec::new();

        unsafe {
            let _ = EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(enum_monitors_proc),
                LPARAM(&mut displays as *mut Vec<Value> as isize),
            );
        }

        Ok(ToolResult::json(
            json!({
                "count": displays.len(),
                "displays": displays
            }),
            0,
        ))
    }

    unsafe extern "system" fn enum_monitors_proc(
        _hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let displays = unsafe { &mut *(lparam.0 as *mut Vec<Value>) };

        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = u32::try_from(std::mem::size_of::<MONITORINFOEXW>()).unwrap_or(0);

        if !unsafe { GetMonitorInfoW(_hmonitor, &mut info.monitorInfo) }.as_bool() {
            return BOOL(1);
        }

        let name = String::from_utf16_lossy(
            &info
                .szDevice
                .iter()
                .take_while(|&&c| c != 0)
                .copied()
                .collect::<Vec<_>>(),
        );

        let rc = &info.monitorInfo.rcMonitor;
        displays.push(json!({
            "name": name,
            "x": rc.left,
            "y": rc.top,
            "width": rc.right - rc.left,
            "height": rc.bottom - rc.top,
            "primary": info.monitorInfo.dwFlags & 1 != 0
        }));

        BOOL(1)
    }
}

#[cfg(not(windows))]
mod win32 {
    use super::*;

    pub fn list_windows_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn get_active_window_fn(
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn get_display_info_fn(
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }
}

pub use win32::*;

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
