//! Recipe — multi-step tool workflows defined in YAML.
//!
//! A recipe chains multiple tool calls into a workflow, with each step's output
//! available as context for subsequent steps. Recipes enable complex automation
//! without writing code — just YAML configuration.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::manifest::{ExecutionPolicy, ExecutorRef, ToolAnnotations, ToolCategory, ToolManifest};
use crate::registry::ToolRegistry;

/// A recipe definition — a sequence of tool calls.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    /// Unique identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Description of what this recipe does.
    pub description: String,
    /// Version.
    pub version: String,
    /// The steps to execute in order.
    pub steps: Vec<RecipeStep>,
    /// Input parameters the recipe expects.
    #[serde(default)]
    pub inputs: Vec<RecipeInput>,
}

impl Recipe {
    /// Load a recipe from a YAML file.
    pub fn from_yaml_file(path: &Path) -> Result<Self, RecipeError> {
        let content = std::fs::read_to_string(path).map_err(|e| RecipeError::Io(e.to_string()))?;
        Self::from_yaml(&content)
    }

    /// Parse a recipe from a YAML string.
    pub fn from_yaml(yaml: &str) -> Result<Self, RecipeError> {
        serde_yml::from_str(yaml).map_err(|e| RecipeError::Parse(e.to_string()))
    }

    /// Serialize to YAML string.
    pub fn to_yaml(&self) -> Result<String, RecipeError> {
        serde_yml::to_string(self).map_err(|e| RecipeError::Serialize(e.to_string()))
    }

    /// Load all recipes from a directory (each .yaml/.yml file is one recipe).
    pub fn load_dir(dir: &Path) -> Result<Vec<Self>, RecipeError> {
        if !dir.is_dir() {
            return Err(RecipeError::Io(format!(
                "{} is not a directory",
                dir.display()
            )));
        }

        let mut recipes = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(|e| RecipeError::Io(e.to_string()))? {
            let entry = entry.map_err(|e| RecipeError::Io(e.to_string()))?;
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext == "yaml" || ext == "yml")
            {
                recipes.push(Self::from_yaml_file(&path)?);
            }
        }
        Ok(recipes)
    }
}

/// Recipe-related errors.
#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("YAML parse error: {0}")]
    Parse(String),
    #[error("serialization error: {0}")]
    Serialize(String),
}

/// A single step in a recipe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeStep {
    /// Step identifier (for referencing output).
    pub id: String,
    /// Tool to call.
    pub tool: String,
    /// Arguments (can reference previous step outputs with $step_id.output).
    #[serde(default)]
    pub args: Value,
    /// Whether to continue on error.
    #[serde(default)]
    pub continue_on_error: bool,
    /// Optional condition (only run if this evaluates to true).
    #[serde(default)]
    pub condition: Option<String>,
}

/// Input parameter definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeInput {
    /// Parameter name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Whether this input is required.
    #[serde(default)]
    pub required: bool,
    /// Default value if not provided.
    #[serde(default)]
    pub default: Option<Value>,
}

/// Recipe execution context — tracks step outputs.
pub struct RecipeContext {
    /// Outputs from each step.
    pub step_outputs: HashMap<String, Value>,
    /// Recipe inputs.
    pub inputs: HashMap<String, Value>,
}

impl RecipeContext {
    pub fn new(inputs: HashMap<String, Value>) -> Self {
        Self {
            step_outputs: HashMap::new(),
            inputs,
        }
    }

    /// Resolve a value that may contain step references.
    pub fn resolve_value(&self, value: &Value) -> Value {
        resolve_references(value, &self.step_outputs, &self.inputs)
    }
}

/// Shared `$id.output` / `$input.name` reference resolution for recipes and
/// pipelines (one implementation; the two shapes differ, the rules do not).
pub fn resolve_references(
    value: &Value,
    outputs: &HashMap<String, Value>,
    inputs: &HashMap<String, Value>,
) -> Value {
    match value {
        Value::String(s) => {
            let mut resolved = s.clone();
            for (id, output) in outputs {
                let pattern = format!("${id}.output");
                if resolved.contains(&pattern) {
                    let output_str = serde_json::to_string(output).unwrap_or_default();
                    resolved = resolved.replace(&pattern, &output_str);
                }
            }
            for (name, input) in inputs {
                let pattern = format!("$input.{name}");
                if resolved.contains(&pattern) {
                    let value_str = match input {
                        Value::String(s) => s.clone(),
                        _ => serde_json::to_string(input).unwrap_or_default(),
                    };
                    resolved = resolved.replace(&pattern, &value_str);
                }
            }
            Value::String(resolved)
        }
        Value::Object(map) => {
            let resolved: HashMap<String, Value> = map
                .iter()
                .map(|(k, v)| (k.clone(), resolve_references(v, outputs, inputs)))
                .collect();
            Value::Object(resolved.into_iter().collect())
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| resolve_references(v, outputs, inputs))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// Recipe executor — runs recipes step by step.
pub struct RecipeExecutor<'a> {
    registry: &'a ToolRegistry,
    executor: &'a dyn ToolExecutor,
    gateway: Option<&'a crate::gateway::ToolGateway>,
}

impl<'a> RecipeExecutor<'a> {
    pub fn new(registry: &'a ToolRegistry, executor: &'a dyn ToolExecutor) -> Self {
        Self {
            registry,
            executor,
            gateway: None,
        }
    }

    /// Route every step through the gateway, so schema validation, permission
    /// checks (including approval cards) and audit all apply to recipe steps
    /// exactly as they do to direct calls.
    pub fn with_gateway(
        registry: &'a ToolRegistry,
        executor: &'a dyn ToolExecutor,
        gateway: &'a crate::gateway::ToolGateway,
    ) -> Self {
        Self {
            registry,
            executor,
            gateway: Some(gateway),
        }
    }

    /// Execute a recipe with the given inputs.
    pub fn execute(
        &self,
        recipe: &Recipe,
        inputs: HashMap<String, Value>,
        ctx: &ExecutionContext,
    ) -> Result<RecipeResult, ToolError> {
        let mut recipe_ctx = RecipeContext::new(inputs);
        let mut step_results = Vec::new();

        for step in &recipe.steps {
            // Check condition if present
            if step
                .condition
                .as_ref()
                .is_some_and(|condition| !self.evaluate_condition(condition, &recipe_ctx))
            {
                step_results.push(StepResult {
                    step_id: step.id.clone(),
                    status: StepStatus::Skipped,
                    output: None,
                });
                continue;
            }

            // Get tool manifest
            let tool = self
                .registry
                .get(&step.tool)
                .ok_or_else(|| ToolError::NotFound(step.tool.clone()))?;

            // Resolve arguments
            let resolved_args = recipe_ctx.resolve_value(&step.args);

            // Execute tool (through the gateway when wired, so validation,
            // permissions and audit apply; direct executor otherwise).
            let executed = match self.gateway {
                Some(gateway) => gateway
                    .invoke(
                        &step.tool,
                        resolved_args.clone(),
                        &crate::gateway::CallContext::agent(ctx.session_id.clone()),
                    )
                    .map(|outcome| outcome.into_result()),
                None => self.executor.execute(tool, resolved_args.clone(), ctx),
            };
            match executed {
                Ok(result) if result.is_success() => {
                    let output = serde_json::to_value(&result).unwrap_or(Value::Null);
                    recipe_ctx
                        .step_outputs
                        .insert(step.id.clone(), output.clone());

                    step_results.push(StepResult {
                        step_id: step.id.clone(),
                        status: StepStatus::Success,
                        output: Some(output),
                    });
                }
                Ok(result) => {
                    // A returned error result is a failed step, not a success:
                    // record it as such (and stop unless told to continue).
                    let detail = result
                        .content
                        .iter()
                        .find_map(|c| match c {
                            crate::result::ToolContent::Text { text } => Some(text.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "tool returned an error".into());
                    if step.continue_on_error {
                        step_results.push(StepResult {
                            step_id: step.id.clone(),
                            status: StepStatus::Error(detail),
                            output: None,
                        });
                    } else {
                        return Err(ToolError::Executor(format!(
                            "recipe step {} failed: {detail}",
                            step.id
                        )));
                    }
                }
                Err(e) => {
                    if step.continue_on_error {
                        step_results.push(StepResult {
                            step_id: step.id.clone(),
                            status: StepStatus::Error(e.to_string()),
                            output: None,
                        });
                    } else {
                        return Err(e);
                    }
                }
            }
        }

        Ok(RecipeResult { step_results })
    }

    fn evaluate_condition(&self, _condition: &str, _ctx: &RecipeContext) -> bool {
        // TODO: Implement condition evaluation
        // For now, always true
        true
    }
}

/// Result of recipe execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeResult {
    pub step_results: Vec<StepResult>,
}

/// Result of a single step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub step_id: String,
    pub status: StepStatus,
    pub output: Option<Value>,
}

/// Step execution status.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum StepStatus {
    Success,
    Skipped,
    Error(String),
}

/// Convert a recipe to a ToolManifest so it can be registered like any tool.
pub fn recipe_to_manifest(recipe: &Recipe) -> ToolManifest {
    let input_schema = {
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();

        for input in &recipe.inputs {
            properties.insert(
                input.name.clone(),
                json!({
                    "type": "string",
                    "description": input.description
                }),
            );
            if input.required {
                required.push(Value::String(input.name.clone()));
            }
        }

        json!({
            "type": "object",
            "properties": properties,
            "required": required
        })
    };

    ToolManifest {
        id: format!("recipe_{}", recipe.id),
        name: recipe.name.clone(),
        description: recipe.description.clone(),
        version: recipe.version.clone(),
        category: ToolCategory::Developer,
        pack_id: Some("recipes".into()),
        input_schema,
        output_schema: None,
        executor: ExecutorRef::Native {
            function: format!("recipe_{}", recipe.id),
        },
        platform: vec![],
        dependencies: vec![],
        annotations: ToolAnnotations::default(),
        execution: ExecutionPolicy::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_context_resolves_step_references() {
        let mut ctx = RecipeContext::new(HashMap::new());
        ctx.step_outputs
            .insert("step1".into(), json!({"value": "hello"}));

        let value = json!({"message": "$step1.output"});
        let resolved = ctx.resolve_value(&value);

        assert!(resolved["message"].as_str().unwrap().contains("hello"));
    }

    #[test]
    fn recipe_context_resolves_input_references() {
        let mut inputs = HashMap::new();
        inputs.insert("name".into(), json!("world"));
        let ctx = RecipeContext::new(inputs);

        let value = json!({"greeting": "Hello $input.name"});
        let resolved = ctx.resolve_value(&value);

        assert_eq!(resolved["greeting"].as_str().unwrap(), "Hello world");
    }

    #[test]
    fn recipe_to_manifest_creates_valid_tool() {
        let recipe = Recipe {
            id: "test".into(),
            name: "Test Recipe".into(),
            description: "A test recipe".into(),
            version: "0.1.0".into(),
            steps: vec![],
            inputs: vec![RecipeInput {
                name: "param1".into(),
                description: "A parameter".into(),
                required: true,
                default: None,
            }],
        };

        let manifest = recipe_to_manifest(&recipe);
        assert_eq!(manifest.id, "recipe_test");
        assert!(manifest.input_schema["required"].as_array().unwrap().len() == 1);
    }
}
