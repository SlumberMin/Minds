//! Tool manifest — what a tool *is*, separate from how it runs.
//!
//! A manifest describes a tool's identity, capabilities, and constraints. The
//! executor (see `executor.rs`) decides how to actually run it. This separation
//! lets the same manifest work across different runtimes and execution strategies.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A unique tool identifier, e.g. "screenshot", "git_status".
pub type ToolId = String;

/// What category a tool belongs to, for UI grouping and discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolCategory {
    Desktop,
    Developer,
    FileMedia,
    System,
    Browser,
    AudioVideo,
    Embedded,
    Web,
    Notebook,
}

/// The platform a tool supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    Windows,
    Linux,
    MacOS,
}

/// Which executor backend runs this tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ExecutorRef {
    /// Rust-native implementation registered in the host.
    Native {
        /// The function name in the native executor registry.
        function: String,
    },
    /// Direct system API call (Win32, UIA, etc.).
    System {
        /// The API or subsystem, e.g. "win32", "uia".
        api: String,
    },
    /// Script in an external runtime.
    Script {
        runtime: ScriptRuntime,
        /// Entry point path or inline code.
        entry: String,
    },
    /// Tool provided by an external MCP server.
    Mcp { server: String, tool: String },
    /// Tool executed via OMP HostTool callback.
    HostTool,
}

/// Script runtime for script executors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScriptRuntime {
    PowerShell,
    Python,
    NodeJs,
}

/// Behavioral hints that directly drive permission decisions.
///
/// These are not documentation — `read_only_hint` causes the permission manager
/// to auto-approve, and `destructive_hint` forces explicit confirmation.
/// Pattern from Windows MCP Server: annotations are load-bearing metadata.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolAnnotations {
    /// Tool does not modify any state → auto-approve in most policies.
    #[serde(default)]
    pub read_only_hint: bool,
    /// Tool may cause irreversible changes → always require confirmation.
    #[serde(default)]
    pub destructive_hint: bool,
    /// Tool accesses external network → needs network permission.
    #[serde(default)]
    pub open_world_hint: bool,
    /// Tool produces the same result for the same input → safe to retry.
    #[serde(default)]
    pub idempotent_hint: bool,
    /// Tool captures screen content → needs screen capture permission.
    #[serde(default)]
    pub requires_screen_capture: bool,
    /// Tool controls keyboard/mouse → needs input control permission.
    #[serde(default)]
    pub requires_input_control: bool,
    /// Tool requires elevated (admin) privileges.
    #[serde(default)]
    pub requires_admin: bool,
}

/// Execution constraints for a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionPolicy {
    /// Maximum execution time in milliseconds.
    pub timeout_ms: u64,
    /// Whether the tool can be cancelled mid-execution.
    pub cancellable: bool,
    /// Maximum output size in bytes before content is moved to an Artifact.
    pub max_output_bytes: usize,
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            cancellable: true,
            max_output_bytes: 32 * 1024,
        }
    }
}

/// The complete definition of a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolManifest {
    /// Unique identifier, e.g. "screenshot".
    pub id: ToolId,
    /// Human-readable display name.
    pub name: String,
    /// Description for the model to understand when to call this tool.
    pub description: String,
    /// Semantic version.
    pub version: String,

    /// Category for UI grouping and discovery.
    pub category: ToolCategory,
    /// Optional tool pack this belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack_id: Option<String>,

    /// JSON Schema for the tool's input parameters.
    pub input_schema: Value,
    /// Optional JSON Schema for structured output validation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,

    /// How this tool is executed.
    pub executor: ExecutorRef,
    /// Platforms this tool supports.
    pub platform: Vec<Platform>,
    /// External dependencies (e.g. "ffmpeg", "python3").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,

    /// Behavioral hints that drive permission decisions.
    #[serde(default)]
    pub annotations: ToolAnnotations,
    /// Execution constraints.
    #[serde(default)]
    pub execution: ExecutionPolicy,
}

impl ToolManifest {
    /// Whether this tool is available on the given platform.
    pub fn supports_platform(&self, platform: Platform) -> bool {
        self.platform.is_empty() || self.platform.contains(&platform)
    }

    /// Whether this tool is read-only (auto-approvable in most policies).
    pub fn is_read_only(&self) -> bool {
        self.annotations.read_only_hint && !self.annotations.destructive_hint
    }
}

/// A collection of related tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPack {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub license: String,
    pub platform: Vec<Platform>,
    pub tools: Vec<ToolManifest>,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_tool() -> ToolManifest {
        ToolManifest {
            id: "test_tool".into(),
            name: "Test Tool".into(),
            description: "A test tool".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: "test_fn".into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        }
    }

    #[test]
    fn platform_check_matches_listed() {
        let tool = sample_tool();
        assert!(tool.supports_platform(Platform::Windows));
        assert!(!tool.supports_platform(Platform::Linux));
    }

    #[test]
    fn empty_platform_means_all() {
        let mut tool = sample_tool();
        tool.platform.clear();
        assert!(tool.supports_platform(Platform::Windows));
        assert!(tool.supports_platform(Platform::Linux));
    }

    #[test]
    fn read_only_requires_both_hints() {
        let mut tool = sample_tool();
        tool.annotations.read_only_hint = true;
        assert!(tool.is_read_only());

        tool.annotations.destructive_hint = true;
        assert!(!tool.is_read_only());
    }

    #[test]
    fn manifest_round_trips_through_json() {
        let tool = sample_tool();
        let json = serde_json::to_string(&tool).unwrap();
        let parsed: ToolManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, tool.id);
        assert_eq!(parsed.category, tool.category);
    }
}
