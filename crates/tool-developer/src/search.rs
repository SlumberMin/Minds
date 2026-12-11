//! Search tools — find files and search code content.

use regex::Regex;
use serde_json::{Value, json};
use walkdir::WalkDir;

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// find_files tool manifest.
pub fn find_files_manifest() -> ToolManifest {
    ToolManifest {
        id: "find_files".into(),
        name: "find_files".into(),
        description: "Find files by name pattern. Uses glob patterns to search for files \
			matching the given criteria. Supports recursive search with depth limit."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern to match filenames (e.g. '*.rs', 'test_*')"
                },
                "cwd": {
                    "type": "string",
                    "description": "Working directory to search (defaults to workspace)"
                },
                "max_depth": {
                    "type": "integer",
                    "description": "Maximum directory depth (default: 10)"
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of results (default: 100)"
                }
            },
            "required": ["pattern"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "find_files".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 30_000,
            ..Default::default()
        },
    }
}

/// search_code tool manifest.
pub fn search_code_manifest() -> ToolManifest {
    ToolManifest {
        id: "search_code".into(),
        name: "search_code".into(),
        description: "Search file contents using regular expressions. Finds lines matching \
			the given pattern across files in the workspace."
            .into(),
        version: "0.1.0".into(),
        category: ToolCategory::Developer,
        pack_id: Some("developer".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Regular expression pattern to search for"
                },
                "cwd": {
                    "type": "string",
                    "description": "Working directory to search (defaults to workspace)"
                },
                "file_pattern": {
                    "type": "string",
                    "description": "Glob pattern to filter files (e.g. '*.rs')"
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of matches (default: 50)"
                },
                "case_insensitive": {
                    "type": "boolean",
                    "description": "Case-insensitive search (default: false)"
                }
            },
            "required": ["pattern"]
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "search_code".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 60_000,
            ..Default::default()
        },
    }
}

/// find_files implementation.
pub fn find_files_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let pattern = args
        .get("pattern")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            ToolError::ValidationFailed(vec!["missing required argument: pattern".into()])
        })?;

    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            ctx.workspace
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| ".".to_string());

    let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
    let max_results = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(100) as usize;

    // Convert glob pattern to regex
    let regex_pattern = glob_to_regex(pattern);
    let re = Regex::new(&regex_pattern)
        .map_err(|e| ToolError::Executor(format!("invalid pattern: {e}")))?;

    let mut results = Vec::new();

    for entry in WalkDir::new(&cwd)
        .max_depth(max_depth)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if results.len() >= max_results {
            break;
        }

        let path = entry.path();
        if let Some(file_name) = path.file_name().and_then(|n| n.to_str())
            && re.is_match(file_name)
        {
            let relative = path.strip_prefix(&cwd).unwrap_or(path);
            results.push(relative.to_string_lossy().to_string());
        }
    }

    let output = json!({
        "pattern": pattern,
        "count": results.len(),
        "files": results
    });

    Ok(ToolResult::json(output, 0))
}

/// search_code implementation.
pub fn search_code_fn(args: Value, ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let pattern = args
        .get("pattern")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            ToolError::ValidationFailed(vec!["missing required argument: pattern".into()])
        })?;

    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            ctx.workspace
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| ".".to_string());

    let file_pattern = args.get("file_pattern").and_then(|v| v.as_str());
    let max_results = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as usize;
    let case_insensitive = args
        .get("case_insensitive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let regex_pattern = if case_insensitive {
        format!("(?i){pattern}")
    } else {
        pattern.to_string()
    };

    let re = Regex::new(&regex_pattern)
        .map_err(|e| ToolError::Executor(format!("invalid regex: {e}")))?;

    let file_re = file_pattern
        .map(|p| {
            let rp = glob_to_regex(p);
            Regex::new(&rp).map_err(|e| ToolError::Executor(format!("invalid file pattern: {e}")))
        })
        .transpose()?;

    let mut matches = Vec::new();

    for entry in WalkDir::new(&cwd)
        .max_depth(10)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if matches.len() >= max_results {
            break;
        }

        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        // Check file pattern filter
        if let Some(ref fre) = file_re
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
            && !fre.is_match(name)
        {
            continue;
        }

        // Skip binary files and large files
        if let Ok(metadata) = path.metadata()
            && metadata.len() > 1_000_000
        {
            continue;
        }

        // Read and search file
        if let Ok(content) = std::fs::read_to_string(path) {
            for (line_num, line) in content.lines().enumerate() {
                if matches.len() >= max_results {
                    break;
                }
                if re.is_match(line) {
                    let relative = path.strip_prefix(&cwd).unwrap_or(path);
                    matches.push(json!({
                        "file": relative.to_string_lossy(),
                        "line": line_num + 1,
                        "content": line.trim()
                    }));
                }
            }
        }
    }

    let output = json!({
        "pattern": pattern,
        "count": matches.len(),
        "matches": matches
    });

    Ok(ToolResult::json(output, 0))
}

/// Convert a simple glob pattern to regex.
fn glob_to_regex(glob: &str) -> String {
    let mut regex = String::from("^");
    for c in glob.chars() {
        match c {
            '*' => regex.push_str(".*"),
            '?' => regex.push('.'),
            '.' => regex.push_str("\\."),
            _ => regex.push(c),
        }
    }
    regex.push('$');
    regex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_to_regex_converts_patterns() {
        assert_eq!(glob_to_regex("*.rs"), "^.*\\.rs$");
        assert_eq!(glob_to_regex("test_?"), "^test_.$");
        assert_eq!(glob_to_regex("file.txt"), "^file\\.txt$");
    }

    #[test]
    fn find_files_manifest_is_valid() {
        let manifest = find_files_manifest();
        assert_eq!(manifest.id, "find_files");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn search_code_manifest_is_valid() {
        let manifest = search_code_manifest();
        assert_eq!(manifest.id, "search_code");
        assert!(manifest.annotations.read_only_hint);
    }
}
