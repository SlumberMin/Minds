//! Pipeline DSL — declarative tool chain definitions.
//!
//! This module provides a declarative DSL for defining tool pipelines,
//! allowing users to chain multiple tools together with data flow.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::registry::ToolRegistry;

/// A pipeline definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pipeline {
    /// Unique identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Pipeline stages.
    pub stages: Vec<PipelineStage>,
    /// Input schema.
    #[serde(default)]
    pub inputs: Vec<PipelineInput>,
}

/// A stage in a pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStage {
    /// Stage identifier.
    pub id: String,
    /// Tool to execute.
    pub tool: String,
    /// Argument mappings (can reference previous outputs).
    #[serde(default)]
    pub args: Value,
    /// Output mapping (what to expose from this stage).
    #[serde(default)]
    pub output_mapping: Option<String>,
    /// Whether to continue on error.
    #[serde(default)]
    pub continue_on_error: bool,
}

/// Pipeline input parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineInput {
    /// Parameter name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Whether required.
    #[serde(default)]
    pub required: bool,
    /// Default value.
    #[serde(default)]
    pub default: Option<Value>,
}

/// Pipeline execution context.
pub struct PipelineContext {
    /// Pipeline inputs.
    pub inputs: HashMap<String, Value>,
    /// Stage outputs.
    pub outputs: HashMap<String, Value>,
}

impl PipelineContext {
    /// Create a new pipeline context.
    pub fn new(inputs: HashMap<String, Value>) -> Self {
        Self {
            inputs,
            outputs: HashMap::new(),
        }
    }

    /// Resolve a value that may contain references.
    pub fn resolve_value(&self, value: &Value) -> Value {
        match value {
            Value::String(s) => {
                let mut resolved = s.clone();

                // Replace $stage.output references
                for (stage_id, output) in &self.outputs {
                    let pattern = format!("${stage_id}.output");
                    if resolved.contains(&pattern) {
                        let output_str = serde_json::to_string(output).unwrap_or_default();
                        resolved = resolved.replace(&pattern, &output_str);
                    }
                }

                // Replace $input.name references
                for (name, value) in &self.inputs {
                    let pattern = format!("$input.{name}");
                    if resolved.contains(&pattern) {
                        let value_str = match value {
                            Value::String(s) => s.clone(),
                            _ => serde_json::to_string(value).unwrap_or_default(),
                        };
                        resolved = resolved.replace(&pattern, &value_str);
                    }
                }

                Value::String(resolved)
            }
            Value::Object(map) => {
                let resolved: HashMap<String, Value> = map
                    .iter()
                    .map(|(k, v)| (k.clone(), self.resolve_value(v)))
                    .collect();
                Value::Object(resolved.into_iter().collect())
            }
            Value::Array(arr) => {
                let resolved: Vec<Value> = arr.iter().map(|v| self.resolve_value(v)).collect();
                Value::Array(resolved)
            }
            _ => value.clone(),
        }
    }
}

/// Pipeline executor.
pub struct PipelineExecutor<'a> {
    registry: &'a ToolRegistry,
    executor: &'a dyn ToolExecutor,
}

impl<'a> PipelineExecutor<'a> {
    /// Create a new pipeline executor.
    pub fn new(registry: &'a ToolRegistry, executor: &'a dyn ToolExecutor) -> Self {
        Self { registry, executor }
    }

    /// Execute a pipeline.
    pub fn execute(
        &self,
        pipeline: &Pipeline,
        inputs: HashMap<String, Value>,
        ctx: &ExecutionContext,
    ) -> Result<PipelineResult, ToolError> {
        let mut pipeline_ctx = PipelineContext::new(inputs);
        let mut stage_results = Vec::new();

        for stage in &pipeline.stages {
            // Get tool
            let tool = self
                .registry
                .get(&stage.tool)
                .ok_or_else(|| ToolError::NotFound(stage.tool.clone()))?;

            // Resolve arguments
            let resolved_args = pipeline_ctx.resolve_value(&stage.args);

            // Execute
            match self.executor.execute(tool, resolved_args, ctx) {
                Ok(result) => {
                    let output = serde_json::to_value(&result).unwrap_or(Value::Null);

                    // Apply output mapping if specified
                    let mapped_output = if let Some(ref mapping) = stage.output_mapping {
                        extract_output(&output, mapping)
                    } else {
                        output.clone()
                    };

                    pipeline_ctx.outputs.insert(stage.id.clone(), mapped_output);

                    stage_results.push(StageResult {
                        stage_id: stage.id.clone(),
                        success: true,
                        output: Some(output),
                        error: None,
                    });
                }
                Err(e) => {
                    if stage.continue_on_error {
                        stage_results.push(StageResult {
                            stage_id: stage.id.clone(),
                            success: false,
                            output: None,
                            error: Some(e.to_string()),
                        });
                    } else {
                        return Err(e);
                    }
                }
            }
        }

        Ok(PipelineResult {
            outputs: pipeline_ctx.outputs,
            stage_results,
        })
    }
}

/// Extract a value from output using a path.
fn extract_output(output: &Value, path: &str) -> Value {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = output;

    for part in parts {
        match current {
            Value::Object(map) => {
                current = map.get(part).unwrap_or(&Value::Null);
            }
            Value::Array(arr) => {
                if let Ok(idx) = part.parse::<usize>() {
                    current = arr.get(idx).unwrap_or(&Value::Null);
                } else {
                    return Value::Null;
                }
            }
            _ => return Value::Null,
        }
    }

    current.clone()
}

/// Result of pipeline execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineResult {
    /// Final outputs.
    pub outputs: HashMap<String, Value>,
    /// Results from each stage.
    pub stage_results: Vec<StageResult>,
}

/// Result of a single stage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StageResult {
    pub stage_id: String,
    pub success: bool,
    pub output: Option<Value>,
    pub error: Option<String>,
}

/// Load a pipeline from YAML.
pub fn load_pipeline(yaml: &str) -> Result<Pipeline, String> {
    serde_yml::from_str(yaml).map_err(|e| format!("解析管道失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_context_resolves_references() {
        let mut inputs = HashMap::new();
        inputs.insert("name".into(), Value::String("world".into()));
        let mut ctx = PipelineContext::new(inputs);
        ctx.outputs
            .insert("step1".into(), Value::String("hello".into()));

        let value = Value::String("$step1.output $input.name".into());
        let resolved = ctx.resolve_value(&value);

        assert!(resolved.as_str().unwrap().contains("hello"));
        assert!(resolved.as_str().unwrap().contains("world"));
    }

    #[test]
    fn extract_output_works() {
        let output = serde_json::json!({
            "data": {
                "value": 42
            }
        });

        let extracted = extract_output(&output, "data.value");
        assert_eq!(extracted, Value::Number(42.into()));
    }
}
