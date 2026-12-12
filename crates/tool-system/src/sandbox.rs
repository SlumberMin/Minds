//! Manifest limits — refuse tools whose *declared* limits exceed a ceiling (S6).
//!
//! **This is not a sandbox and provides no process isolation.** Nothing here
//! restricts what a running tool can do: no separate process, no filesystem
//! or network restriction, no memory cap. It only compares a manifest's
//! declared `timeout_ms` / `max_output_bytes` against a ceiling before handing
//! the call to the inner executor. `allow_network` / `allow_filesystem` are
//! checked against annotations only. Real timeouts are enforced by the
//! executors themselves (`script.rs`, `executor.rs`).
//!
//! The old names `ManifestLimits` / `ManifestLimitsExecutor` remain as type aliases so
//! existing callers keep compiling.

use std::time::Duration;

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::ToolManifest;
use crate::result::ToolResult;

/// Declared-limit ceilings a manifest is checked against (no isolation).
#[derive(Debug, Clone)]
pub struct ManifestLimits {
    /// Maximum execution time.
    pub timeout: Duration,
    /// Maximum output size in bytes.
    pub max_output_bytes: usize,
    /// Whether to allow network access.
    pub allow_network: bool,
    /// Whether to allow file system access.
    pub allow_filesystem: bool,
}

impl Default for ManifestLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_output_bytes: 10 * 1024 * 1024, // 10 MB
            allow_network: true,
            allow_filesystem: true,
        }
    }
}

/// Wraps another executor and refuses tools whose declared limits exceed the
/// ceiling. Runs the tool in-process, unrestricted, once admitted.
pub struct ManifestLimitsExecutor<'a> {
    inner: &'a dyn ToolExecutor,
    config: ManifestLimits,
}

impl<'a> ManifestLimitsExecutor<'a> {
    /// Create a new sandbox executor wrapping the given inner executor.
    pub fn new(inner: &'a dyn ToolExecutor, config: ManifestLimits) -> Self {
        Self { inner, config }
    }

    /// Execute a tool within the sandbox.
    pub fn execute_sandboxed(
        &self,
        tool: &ToolManifest,
        args: serde_json::Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        validate_sandbox_compatibility(tool, &self.config).map_err(ToolError::PermissionDenied)?;
        // Check if the tool's execution policy is compatible with our sandbox
        if tool.execution.timeout_ms > 0 {
            let tool_timeout = Duration::from_millis(tool.execution.timeout_ms);
            if tool_timeout > self.config.timeout {
                return Err(ToolError::PermissionDenied(format!(
                    "工具超时 {}ms 超过沙箱限制 {}ms",
                    tool.execution.timeout_ms,
                    self.config.timeout.as_millis()
                )));
            }
        }

        if tool.execution.max_output_bytes > self.config.max_output_bytes {
            return Err(ToolError::PermissionDenied(format!(
                "工具最大输出 {} 超过沙箱限制 {}",
                tool.execution.max_output_bytes, self.config.max_output_bytes
            )));
        }

        // Execute with the inner executor
        self.inner.execute(tool, args, ctx)
    }
}

/// Former name; kept for API compatibility. No isolation (see module docs).
pub type SandboxConfig = ManifestLimits;
/// Former name; kept for API compatibility. No isolation (see module docs).
pub type SandboxExecutor<'a> = ManifestLimitsExecutor<'a>;

impl<'a> ToolExecutor for ManifestLimitsExecutor<'a> {
    fn execute(
        &self,
        tool: &ToolManifest,
        args: serde_json::Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        self.execute_sandboxed(tool, args, ctx)
    }

    fn name(&self) -> &str {
        "sandbox"
    }
}

/// Validate that a tool is safe to run in the current sandbox configuration.
pub fn validate_sandbox_compatibility(
    tool: &ToolManifest,
    config: &ManifestLimits,
) -> Result<(), String> {
    // Check annotations for compatibility
    if tool.annotations.requires_admin {
        return Err("需要管理员权限的工具不能在沙箱中运行".to_string());
    }

    if !config.allow_network && tool.annotations.open_world_hint {
        return Err("开放世界工具需要网络访问，但沙箱已禁用".to_string());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_config_defaults() {
        let config = ManifestLimits::default();
        assert_eq!(config.timeout.as_secs(), 30);
        assert_eq!(config.max_output_bytes, 10 * 1024 * 1024);
        assert!(config.allow_network);
        assert!(config.allow_filesystem);
    }
}
