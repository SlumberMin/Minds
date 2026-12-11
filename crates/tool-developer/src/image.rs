//! Image tools — image information and processing.

use std::path::Path;

use image::GenericImageView;
use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// image_info tool manifest.
pub fn image_info_manifest() -> ToolManifest {
    ToolManifest {
        id: "image_info".into(),
        name: "image_info".into(),
        description: "Get information about an image file: dimensions, format, color type, \
			and file size."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::FileMedia,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the image file"
                }
            },
            "required": ["path"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "image_info".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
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

/// image_resize tool manifest.
pub fn image_resize_manifest() -> ToolManifest {
    ToolManifest {
        id: "image_resize".into(),
        name: "image_resize".into(),
        description: "Resize an image to the specified dimensions. Supports PNG, JPEG, and WebP \
			formats. Output is saved to a new file."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::FileMedia,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "input": {
                    "type": "string",
                    "description": "Path to the input image file"
                },
                "output": {
                    "type": "string",
                    "description": "Path for the output image file"
                },
                "width": {
                    "type": "integer",
                    "description": "Target width in pixels"
                },
                "height": {
                    "type": "integer",
                    "description": "Target height in pixels"
                },
                "maintain_aspect": {
                    "type": "boolean",
                    "description": "Maintain aspect ratio (default: true)"
                }
            },
            "required": ["input", "output"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "image_resize".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            destructive_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 30_000,
            ..Default::default()
        },
    }
}

/// image_info implementation.
pub fn image_info_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let path_str = args.get("path").and_then(|v| v.as_str()).ok_or_else(|| {
        ToolError::ValidationFailed(vec!["missing required argument: path".into()])
    })?;

    let path = resolve_path(path_str, ctx);

    if !path.exists() {
        return Ok(ToolResult::error(
            format!("image not found: {}", path.display()),
            "not_found",
            0,
        ));
    }

    let metadata = path
        .metadata()
        .map_err(|e| ToolError::Executor(format!("failed to read metadata: {e}")))?;

    let img = image::open(&path)
        .map_err(|e| ToolError::Executor(format!("failed to open image: {e}")))?;

    let (width, height) = img.dimensions();
    let color = img.color();
    let format = image::ImageReader::open(&path)
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .map(|_| detect_format(&path))
        .unwrap_or_else(|| "unknown".to_string());

    let output = json!({
        "path": path.to_string_lossy(),
        "width": width,
        "height": height,
        "format": format,
        "color_type": format!("{:?}", color),
        "file_size": metadata.len()
    });

    Ok(ToolResult::json(output, 0))
}

/// image_resize implementation.
pub fn image_resize_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let input_str = args.get("input").and_then(|v| v.as_str()).ok_or_else(|| {
        ToolError::ValidationFailed(vec!["missing required argument: input".into()])
    })?;

    let output_str = args.get("output").and_then(|v| v.as_str()).ok_or_else(|| {
        ToolError::ValidationFailed(vec!["missing required argument: output".into()])
    })?;

    let input = resolve_path(input_str, ctx);
    let output = resolve_path(output_str, ctx);

    if !input.exists() {
        return Ok(ToolResult::error(
            format!("input image not found: {}", input.display()),
            "not_found",
            0,
        ));
    }

    let width = args.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
    let height = args
        .get("height")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    let maintain_aspect = args
        .get("maintain_aspect")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let img = image::open(&input)
        .map_err(|e| ToolError::Executor(format!("failed to open image: {e}")))?;

    let resized = match (width, height) {
        (Some(w), Some(h)) => {
            if maintain_aspect {
                img.resize(w, h, image::imageops::FilterType::Lanczos3)
            } else {
                img.resize_exact(w, h, image::imageops::FilterType::Lanczos3)
            }
        }
        (Some(w), None) => img.resize(w, u32::MAX, image::imageops::FilterType::Lanczos3),
        (None, Some(h)) => img.resize(u32::MAX, h, image::imageops::FilterType::Lanczos3),
        (None, None) => {
            return Ok(ToolResult::error(
                "at least one of width or height must be specified",
                "invalid_args",
                0,
            ));
        }
    };

    resized
        .save(&output)
        .map_err(|e| ToolError::Executor(format!("failed to save image: {e}")))?;

    let result_output = json!({
        "input": input.to_string_lossy(),
        "output": output.to_string_lossy(),
        "width": resized.width(),
        "height": resized.height()
    });

    Ok(ToolResult::json(result_output, 0))
}

/// Resolve a path relative to workspace if not absolute.
fn resolve_path(path_str: &str, ctx: &ExecutionContext) -> std::path::PathBuf {
    let path = Path::new(path_str);
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(workspace) = &ctx.workspace {
        workspace.join(path_str)
    } else {
        path.to_path_buf()
    }
}

/// Detect image format from file extension.
fn detect_format(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
    {
        Some(ref ext) if ext == "png" => "png".to_string(),
        Some(ref ext) if ext == "jpg" || ext == "jpeg" => "jpeg".to_string(),
        Some(ref ext) if ext == "webp" => "webp".to_string(),
        Some(ref ext) if ext == "gif" => "gif".to_string(),
        Some(ref ext) if ext == "bmp" => "bmp".to_string(),
        _ => "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_info_manifest_is_valid() {
        let manifest = image_info_manifest();
        assert_eq!(manifest.id, "image_info");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn image_resize_manifest_is_valid() {
        let manifest = image_resize_manifest();
        assert_eq!(manifest.id, "image_resize");
        assert!(manifest.annotations.destructive_hint);
    }

    #[test]
    fn detect_format_identifies_extensions() {
        assert_eq!(detect_format(Path::new("test.png")), "png");
        assert_eq!(detect_format(Path::new("test.jpg")), "jpeg");
        assert_eq!(detect_format(Path::new("test.jpeg")), "jpeg");
        assert_eq!(detect_format(Path::new("test.webp")), "webp");
        assert_eq!(detect_format(Path::new("test.unknown")), "unknown");
    }
}
