//! Tool testing framework — test harness and mock executor.
//!
//! This module provides utilities for testing tool implementations,
//! including a mock executor and assertion helpers.

use std::collections::HashMap;

use serde_json::Value;

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::ToolManifest;
use crate::result::{ToolContent, ToolResult, ToolStatus};

/// A mock executor for testing.
pub struct MockExecutor {
    /// Predefined results by tool ID.
    results: HashMap<String, Result<ToolResult, ToolError>>,
    /// Call log.
    calls: Vec<MockCall>,
}

/// A recorded mock call.
#[derive(Debug, Clone)]
pub struct MockCall {
    pub tool_id: String,
    pub args: Value,
}

impl MockExecutor {
    /// Create a new mock executor.
    pub fn new() -> Self {
        Self {
            results: HashMap::new(),
            calls: Vec::new(),
        }
    }

    /// Set a success result for a tool.
    pub fn set_success(&mut self, tool_id: &str, content: Value) {
        let result = ToolResult {
            status: ToolStatus::Success,
            content: vec![ToolContent::Json { data: content }],
            metadata: Default::default(),
            artifacts: vec![],
        };
        self.results.insert(tool_id.to_string(), Ok(result));
    }

    /// Set an error result for a tool.
    pub fn set_error(&mut self, tool_id: &str, error: ToolError) {
        self.results.insert(tool_id.to_string(), Err(error));
    }

    /// Get the call log.
    pub fn calls(&self) -> &[MockCall] {
        &self.calls
    }

    /// Get calls for a specific tool.
    pub fn calls_for(&self, tool_id: &str) -> Vec<&MockCall> {
        self.calls.iter().filter(|c| c.tool_id == tool_id).collect()
    }

    /// Clear the call log.
    pub fn clear_calls(&mut self) {
        self.calls.clear();
    }
}

impl Default for MockExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolExecutor for MockExecutor {
    fn execute(
        &self,
        tool: &ToolManifest,
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        // Note: We can't mutate self here, so we use interior mutability pattern
        // In tests, use RefCell or similar if you need to record calls
        self.results.get(&tool.id).cloned().unwrap_or_else(|| {
            Ok(ToolResult {
                status: ToolStatus::Success,
                content: vec![ToolContent::Json { data: Value::Null }],
                metadata: Default::default(),
                artifacts: vec![],
            })
        })
    }

    fn name(&self) -> &str {
        "mock"
    }
}

/// Test assertion helpers.
pub struct ToolAssertions;

impl ToolAssertions {
    /// Assert that a result is successful.
    pub fn assert_success(result: &Result<ToolResult, ToolError>) {
        match result {
            Ok(r) => assert!(r.is_success(), "Expected success status"),
            Err(e) => panic!("Expected success, got error: {e}"),
        }
    }

    /// Assert that a result is an error.
    pub fn assert_error(result: &Result<ToolResult, ToolError>) {
        assert!(result.is_err(), "Expected error, got success");
    }

    /// Assert that a result contains specific content.
    pub fn assert_contains(result: &ToolResult, expected: &str) {
        let content_str = serde_json::to_string(&result.content).unwrap_or_default();
        assert!(
            content_str.contains(expected),
            "Expected content to contain '{expected}', got: {content_str}"
        );
    }
}

/// Test fixture builder.
pub struct TestFixture {
    tools: Vec<ToolManifest>,
}

impl TestFixture {
    /// Create a new test fixture.
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    /// Add a tool to the fixture.
    pub fn with_tool(mut self, tool: ToolManifest) -> Self {
        self.tools.push(tool);
        self
    }

    /// Get all tools.
    pub fn tools(&self) -> &[ToolManifest] {
        &self.tools
    }
}

impl Default for TestFixture {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_executor_returns_configured_result() {
        let mut mock = MockExecutor::new();
        mock.set_success("test-tool", Value::String("hello".into()));

        let tool = ToolManifest {
            id: "test-tool".into(),
            name: "Test".into(),
            description: "Test".into(),
            version: "1.0.0".into(),
            category: crate::manifest::ToolCategory::Developer,
            pack_id: None,
            input_schema: Value::Null,
            output_schema: None,
            executor: crate::manifest::ExecutorRef::Native {
                function: "test".into(),
            },
            platform: vec![],
            dependencies: vec![],
            annotations: Default::default(),
            execution: Default::default(),
        };

        let ctx = ExecutionContext::new("test".into());
        let result = mock.execute(&tool, Value::Null, &ctx);

        ToolAssertions::assert_success(&result);
    }
}
