//! Routing executor — dispatches tool calls to the correct executor backend.
//!
//! The `RoutingExecutor` inspects a tool's `ExecutorRef` and routes execution
//! to the appropriate backend: Native, Script, or MCP. This provides a single
//! entry point for all tool execution regardless of implementation language.

use std::sync::Arc;

use serde_json::Value;

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::ToolManifest;
use crate::result::ToolResult;

/// Routes tool calls to the correct executor based on the tool's ExecutorRef.
///
/// Register each backend executor once, then call `execute()` with any tool —
/// the router inspects `tool.executor` and dispatches accordingly.
pub struct RoutingExecutor {
    native: Option<Arc<dyn ToolExecutor>>,
    script: Option<Arc<dyn ToolExecutor>>,
    mcp: Option<Arc<dyn ToolExecutor>>,
}

impl RoutingExecutor {
    pub fn new() -> Self {
        Self {
            native: None,
            script: None,
            mcp: None,
        }
    }

    /// Register the native executor backend.
    pub fn with_native(mut self, executor: Arc<dyn ToolExecutor>) -> Self {
        self.native = Some(executor);
        self
    }

    /// Register the script executor backend.
    pub fn with_script(mut self, executor: Arc<dyn ToolExecutor>) -> Self {
        self.script = Some(executor);
        self
    }

    /// Register the MCP executor backend.
    pub fn with_mcp(mut self, executor: Arc<dyn ToolExecutor>) -> Self {
        self.mcp = Some(executor);
        self
    }

    fn executor_for(&self, tool: &ToolManifest) -> Result<&Arc<dyn ToolExecutor>, ToolError> {
        match &tool.executor {
            crate::manifest::ExecutorRef::Native { .. }
            | crate::manifest::ExecutorRef::HostTool => self
                .native
                .as_ref()
                .ok_or_else(|| ToolError::Executor("native executor not registered".into())),
            crate::manifest::ExecutorRef::Script { .. } => self
                .script
                .as_ref()
                .ok_or_else(|| ToolError::Executor("script executor not registered".into())),
            crate::manifest::ExecutorRef::Mcp { .. } => self
                .mcp
                .as_ref()
                .ok_or_else(|| ToolError::Executor("MCP executor not registered".into())),
            crate::manifest::ExecutorRef::System { .. } => {
                // System tools are handled by the native executor (they call Win32 etc.)
                self.native
                    .as_ref()
                    .ok_or_else(|| ToolError::Executor("native executor not registered".into()))
            }
        }
    }
}

impl Default for RoutingExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolExecutor for RoutingExecutor {
    fn execute(
        &self,
        tool: &ToolManifest,
        args: Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let executor = self.executor_for(tool)?;
        executor.execute(tool, args, ctx)
    }

    fn name(&self) -> &str {
        "routing"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::NativeExecutor;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
    use serde_json::json;

    #[test]
    fn routing_dispatches_to_native() {
        let mut native = NativeExecutor::new();
        native.register("echo", |args, _ctx| {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            Ok(ToolResult::text(text, 0))
        });

        let router = RoutingExecutor::new().with_native(Arc::new(native));

        let tool = ToolManifest {
            id: "echo".into(),
            name: "echo".into(),
            description: "echo".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: "echo".into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        };

        let ctx = ExecutionContext::new("test".into());
        let result = router
            .execute(&tool, json!({"text": "hello"}), &ctx)
            .unwrap();
        assert!(result.is_success());
    }

    #[test]
    fn routing_returns_error_for_unregistered_backend() {
        let router = RoutingExecutor::new(); // no backends registered

        let tool = ToolManifest {
            id: "test".into(),
            name: "test".into(),
            description: "test".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Script {
                runtime: crate::manifest::ScriptRuntime::Python,
                entry: "print('hello')".into(),
            },
            platform: vec![],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        };

        let ctx = ExecutionContext::new("test".into());
        let result = router.execute(&tool, json!({}), &ctx);
        assert!(result.is_err());
    }
}
