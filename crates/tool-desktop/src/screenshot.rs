//! Screenshot tools — capture screen, window, or region.

use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// screenshot tool manifest.
pub fn screenshot_manifest() -> ToolManifest {
    ToolManifest {
        id: "screenshot".into(),
        name: "screenshot".into(),
        description: "Capture a screenshot of the entire screen. Saves to a PNG file.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "output": {
                    "type": "string",
                    "description": "Output file path (default: temp/screenshot.png)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "screenshot".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            requires_screen_capture: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 15_000,
            ..Default::default()
        },
    }
}

/// capture_window tool manifest.
pub fn capture_window_manifest() -> ToolManifest {
    ToolManifest {
        id: "capture_window".into(),
        name: "capture_window".into(),
        description: "Capture a screenshot of a specific window by title. Saves to a PNG file."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "Window title to capture (partial match)"
                },
                "output": {
                    "type": "string",
                    "description": "Output file path (default: temp/window.png)"
                }
            },
            "required": ["title"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "capture_window".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            requires_screen_capture: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 15_000,
            ..Default::default()
        },
    }
}

/// capture_region tool manifest.
pub fn capture_region_manifest() -> ToolManifest {
    ToolManifest {
        id: "capture_region".into(),
        name: "capture_region".into(),
        description: "Capture a rectangular region of the screen. Saves to a PNG file.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::Desktop,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "x": {
                    "type": "integer",
                    "description": "Left coordinate"
                },
                "y": {
                    "type": "integer",
                    "description": "Top coordinate"
                },
                "width": {
                    "type": "integer",
                    "description": "Width in pixels"
                },
                "height": {
                    "type": "integer",
                    "description": "Height in pixels"
                },
                "output": {
                    "type": "string",
                    "description": "Output file path (default: temp/region.png)"
                }
            },
            "required": ["x", "y", "width", "height"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "capture_region".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            requires_screen_capture: true,
            open_world_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 15_000,
            ..Default::default()
        },
    }
}

#[cfg(windows)]
mod win32 {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::HSTRING;

    fn get_default_output(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    fn save_rgba_to_png(
        path: &PathBuf,
        data: &[u8],
        width: u32,
        height: u32,
    ) -> Result<(), ToolError> {
        let img = image::RgbaImage::from_raw(width, height, data.to_vec())
            .ok_or_else(|| ToolError::Executor("failed to create image".into()))?;
        img.save(path)
            .map_err(|e| ToolError::Executor(format!("failed to save PNG: {e}")))?;
        Ok(())
    }

    fn capture_rect(
        left: i32,
        top: i32,
        width: i32,
        height: i32,
        output: &PathBuf,
    ) -> Result<(), ToolError> {
        unsafe {
            let hwnd = GetDesktopWindow();
            let hdc = GetDC(hwnd);
            let mem_dc = CreateCompatibleDC(hdc);
            let bitmap = CreateCompatibleBitmap(hdc, width, height);
            let old = SelectObject(mem_dc, bitmap);
            let _ = BitBlt(mem_dc, 0, 0, width, height, hdc, left, top, SRCCOPY);
            SelectObject(mem_dc, old);

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let pixel_bytes = usize::try_from(width)
                .ok()
                .zip(usize::try_from(height).ok())
                .and_then(|(w, h)| w.checked_mul(h))
                .and_then(|n| n.checked_mul(4))
                .filter(|bytes| *bytes <= 256 * 1024 * 1024)
                .ok_or_else(|| ToolError::Executor("capture region too large".into()))?;
            let mut pixels = vec![0u8; pixel_bytes];
            GetDIBits(
                mem_dc,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            // Convert BGRA to RGBA
            for chunk in pixels.as_chunks_mut::<4>().0 {
                chunk.swap(0, 2);
            }

            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(mem_dc);
            ReleaseDC(hwnd, hdc);

            save_rgba_to_png(output, &pixels, width as u32, height as u32)?;
        }
        Ok(())
    }

    pub fn screenshot_fn(args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        let output = args
            .get("output")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| get_default_output("screenshot.png"));

        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };

        capture_rect(0, 0, width, height, &output)?;

        Ok(ToolResult::json(
            json!({
                "output": output.to_string_lossy(),
                "width": width,
                "height": height
            }),
            0,
        ))
    }

    pub fn capture_window_fn(
        args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let title = args
            .get("title")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::ValidationFailed(vec!["missing title".into()]))?;
        let output = args
            .get("output")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| get_default_output("window.png"));

        let hstring = HSTRING::from(title);
        let hwnd = unsafe { FindWindowW(None, &hstring) };

        let hwnd = match hwnd {
            Ok(h) if !h.is_invalid() => h,
            _ => return Ok(ToolResult::error("window not found", "not_found", 0)),
        };

        let mut rect = windows::Win32::Foundation::RECT::default();
        unsafe {
            GetWindowRect(hwnd, &mut rect)
                .map_err(|e| ToolError::Executor(format!("GetWindowRect failed: {e}")))?;
        }

        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        capture_rect(rect.left, rect.top, width, height, &output)?;

        Ok(ToolResult::json(
            json!({
                "output": output.to_string_lossy(),
                "width": width,
                "height": height
            }),
            0,
        ))
    }

    pub fn capture_region_fn(
        args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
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
        let width = args
            .get("width")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| ToolError::ValidationFailed(vec!["missing width".into()]))?
            as i32;
        let height = args
            .get("height")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| ToolError::ValidationFailed(vec!["missing height".into()]))?
            as i32;

        let output = args
            .get("output")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| get_default_output("region.png"));

        capture_rect(x, y, width, height, &output)?;

        Ok(ToolResult::json(
            json!({
                "output": output.to_string_lossy(),
                "width": width,
                "height": height
            }),
            0,
        ))
    }
}

#[cfg(not(windows))]
mod win32 {
    use super::*;

    pub fn screenshot_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn capture_window_fn(
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn capture_region_fn(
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
    fn screenshot_manifest_is_valid() {
        let manifest = screenshot_manifest();
        assert_eq!(manifest.id, "screenshot");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn capture_window_manifest_is_valid() {
        let manifest = capture_window_manifest();
        assert_eq!(manifest.id, "capture_window");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn capture_region_manifest_is_valid() {
        let manifest = capture_region_manifest();
        assert_eq!(manifest.id, "capture_region");
        assert!(manifest.annotations.read_only_hint);
    }
}
