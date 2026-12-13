//! Recipe — multi-step tool workflows defined in YAML.
//!
//! A recipe chains multiple tool calls into a workflow, with each step's output
//! available as context for subsequent steps. Recipes enable complex automation
//! without writing code — just YAML configuration.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::executor::{ExecutionContext, ToolError, ToolExecutor};
use crate::gateway::{CallContext, ToolGateway};
use crate::manifest::{ExecutionPolicy, ExecutorRef, ToolAnnotations, ToolCategory, ToolManifest};
use crate::registry::ToolRegistry;

pub type RecipeCatalog = BTreeMap<String, Arc<Recipe>>;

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
        let mut ids = HashSet::new();
        for entry in std::fs::read_dir(dir).map_err(|e| RecipeError::Io(e.to_string()))? {
            let entry = entry.map_err(|e| RecipeError::Io(e.to_string()))?;
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext == "yaml" || ext == "yml")
            {
                let recipe = Self::from_yaml_file(&path)?;
                if recipe.id.trim().is_empty() || !ids.insert(recipe.id.clone()) {
                    return Err(RecipeError::Parse(format!(
                        "配方 ID 为空或重复：{}",
                        recipe.id
                    )));
                }
                recipes.push(recipe);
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
#[serde(deny_unknown_fields)]
pub struct RecipeStep {
    /// Step identifier (for referencing output).
    pub id: String,
    /// Tool to call.
    pub tool: String,
    /// Arguments (can reference previous step outputs with $step_id.output).
    #[serde(default = "empty_args")]
    pub args: Value,
    /// Whether to continue on error.
    #[serde(default)]
    pub continue_on_error: bool,
    /// A missing condition runs the step. An explicitly invalid one must not.
    #[serde(
        default,
        deserialize_with = "validation::condition",
        skip_serializing_if = "Option::is_none"
    )]
    pub condition: Option<String>,
}

fn empty_args() -> Value {
    json!({})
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
            if let Some(value) = s.strip_prefix("$input.").and_then(|name| inputs.get(name)) {
                return value.clone();
            }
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

mod validation;

/// A gateway owns its own registry lookup. Never borrow a registry guard
/// across invoke, approval, or a tool call.
pub enum RecipeExecutor<'a> {
    Direct(&'a ToolRegistry, &'a dyn ToolExecutor),
    Gateway(&'a ToolGateway),
}

impl<'a> RecipeExecutor<'a> {
    pub fn new(registry: &'a ToolRegistry, executor: &'a dyn ToolExecutor) -> Self {
        Self::Direct(registry, executor)
    }

    pub fn with_gateway(gateway: &'a ToolGateway) -> Self {
        Self::Gateway(gateway)
    }

    pub fn execute(
        &self,
        recipe: &Recipe,
        inputs: HashMap<String, Value>,
        ctx: &ExecutionContext,
    ) -> Result<RecipeResult, ToolError> {
        self.execute_checked(recipe, inputs, ctx, || Ok(()))
    }

    /// Recheck the originating session between steps, even when a previous
    /// tool waited for approval. A lost session always aborts the recipe.
    pub fn execute_checked(
        &self,
        recipe: &Recipe,
        mut inputs: HashMap<String, Value>,
        ctx: &ExecutionContext,
        check_session: impl Fn() -> Result<(), ToolError>,
    ) -> Result<RecipeResult, ToolError> {
        let plan = validation::prepare(recipe, &mut inputs)?;
        let mut recipe_ctx = RecipeContext::new(inputs);
        let mut step_results = Vec::new();
        let mut call = CallContext::agent(ctx.session_id.clone());
        call.workspace = ctx.workspace.clone();

        for (step, run) in recipe.steps.iter().zip(plan) {
            let mut record = StepResult {
                step_id: step.id.clone(),
                status: StepStatus::Skipped,
                output: None,
            };
            if run {
                check_session()?;
                let args = recipe_ctx.resolve_value(&step.args);
                let executed = match self {
                    Self::Gateway(gateway) => gateway
                        .invoke(&step.tool, args, &call)
                        .map(|outcome| outcome.into_result()),
                    Self::Direct(registry, executor) => registry
                        .get(&step.tool)
                        .ok_or_else(|| ToolError::NotFound(step.tool.clone()))
                        .and_then(|tool| executor.execute(tool, args, ctx)),
                };
                let result = executed.and_then(|result| {
                    if result.is_success() {
                        Ok(result)
                    } else {
                        Err(ToolError::Executor(format!(
                            "recipe step {} failed: {}",
                            step.id,
                            result.text_content().unwrap_or("tool returned an error")
                        )))
                    }
                });
                match result {
                    Ok(result) => {
                        let output = serde_json::to_value(&result)
                            .map_err(|e| ToolError::Executor(e.to_string()))?;
                        recipe_ctx.step_outputs.insert(step.id.clone(), output);
                        record.status = StepStatus::Success;
                        record.output = Some(result);
                    }
                    Err(error) if step.continue_on_error => {
                        record.status = StepStatus::Error(error.to_string())
                    }
                    Err(error) => return Err(error),
                }
            }
            step_results.push(record);
        }
        Ok(RecipeResult { step_results })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeResult {
    pub step_results: Vec<StepResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepResult {
    pub step_id: String,
    #[serde(flatten)]
    pub status: StepStatus,
    pub output: Option<crate::result::ToolResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", content = "message", rename_all = "kebab-case")]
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
mod tests;
