use super::{Recipe, ToolError};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(super) fn condition<'de, D: Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    match Value::deserialize(de)? {
        Value::Bool(flag) => Ok(Some(flag.to_string())),
        Value::String(expression) => Ok(Some(expression)),
        _ => Err(serde::de::Error::custom(
            "不支持该条件，仅支持 true、false 或 $input.名称",
        )),
    }
}

/// Check the entire plan before any tool can have side effects.
pub(super) fn prepare(
    recipe: &Recipe,
    inputs: &mut HashMap<String, Value>,
) -> Result<Vec<bool>, ToolError> {
    let invalid = |message| ToolError::ValidationFailed(vec![message]);
    if recipe.steps.is_empty() {
        return Err(invalid("配方没有步骤".into()));
    }
    for input in &recipe.inputs {
        if !inputs.contains_key(&input.name) {
            if let Some(default) = &input.default {
                inputs.insert(input.name.clone(), default.clone());
            } else if input.required {
                return Err(invalid(format!("缺少配方输入：{}", input.name)));
            }
        }
    }
    let mut ids = HashSet::new();
    let mut plan = Vec::new();
    for step in &recipe.steps {
        if step.id.trim().is_empty()
            || !ids.insert(&step.id)
            || step.tool.trim().is_empty()
            || !step.args.is_object()
        {
            return Err(invalid(format!(
                "无效步骤 {}：需要唯一 ID、工具名和对象参数",
                step.id
            )));
        }
        let run = match step.condition.as_deref().map(str::trim) {
            None | Some("true") => true,
            Some("false") => false,
            Some(expression) => expression
                .strip_prefix("$input.")
                .filter(|name| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-'))
                })
                .and_then(|name| inputs.get(name))
                .and_then(Value::as_bool)
                .ok_or_else(|| {
                    invalid(format!(
                        "步骤 {} 的条件不支持或输入不是布尔值，仅支持 true、false 或 $input.名称",
                        step.id
                    ))
                })?,
        };
        plan.push(run);
    }
    Ok(plan)
}
