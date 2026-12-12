//! Tool argument validation against JSON Schema (roadmap Phase 3).
//!
//! Extracted from `minds-tool-system`'s `validate` module so validation is a
//! reusable crate with structured issues instead of formatted strings. The
//! tool gateway turns issues back into model-readable text at its boundary;
//! other callers can consume the structure directly.
//!
//! Format checks (`format: email`, `date-time`, …) are enforced only when the
//! schema opts in via the `format` keyword — the underlying `jsonschema`
//! crate validates formats that are enabled by default in 2020-12.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One validation failure, structured so callers can render it for a model,
/// a user, or a log without re-parsing a sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    /// JSON Pointer-ish instance path (`/path`, `/items/0`); empty for the
    /// root value itself.
    pub path: String,
    /// Human/model-readable description ("\"abc\" is not of type \"integer\"").
    pub message: String,
}

impl std::fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

/// Validate `args` against a JSON Schema (2020-12).
///
/// Returns `Ok(())` when valid, `Err(issues)` otherwise. An unparseable
/// schema is reported as a single issue at the root rather than panicking —
/// a broken tool definition must not take down the gateway.
pub fn validate_args(schema: &Value, args: &Value) -> Result<(), Vec<ValidationIssue>> {
    let validator = jsonschema::validator_for(schema).map_err(|error| {
        vec![ValidationIssue {
            path: String::new(),
            message: format!("invalid schema: {error}"),
        }]
    })?;

    let issues: Vec<ValidationIssue> = validator
        .iter_errors(args)
        .map(|error| ValidationIssue {
            path: error.instance_path.to_string(),
            message: error.to_string(),
        })
        .collect();

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn valid_args_pass() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "count": { "type": "integer" }
            },
            "required": ["path"]
        });
        let args = json!({ "path": "/some/file", "count": 5 });
        assert!(validate_args(&schema, &args).is_ok());
    }

    #[test]
    fn missing_required_param_is_structured() {
        let schema = json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        });
        let issues = validate_args(&schema, &json!({})).unwrap_err();
        assert!(!issues.is_empty());
        assert!(issues.iter().all(|i| !i.message.is_empty()));
    }

    #[test]
    fn wrong_type_reports_instance_path() {
        let schema = json!({
            "type": "object",
            "properties": { "path": { "type": "string" } }
        });
        let issues = validate_args(&schema, &json!({ "path": 123 })).unwrap_err();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "/path");
        assert!(issues[0].to_string().starts_with("/path:"));
    }

    #[test]
    fn enum_and_bounds_are_enforced() {
        let schema = json!({
            "type": "object",
            "properties": {
                "mode": { "enum": ["fast", "slow"] },
                "n": { "type": "integer", "minimum": 1, "maximum": 3 }
            }
        });
        assert!(validate_args(&schema, &json!({ "mode": "fast", "n": 2 })).is_ok());
        assert!(validate_args(&schema, &json!({ "mode": "medium" })).is_err());
        assert!(validate_args(&schema, &json!({ "n": 9 })).is_err());
    }

    #[test]
    fn nested_path_is_reported() {
        let schema = json!({
            "type": "object",
            "properties": {
                "items": {
                    "type": "array",
                    "items": { "type": "integer" }
                }
            }
        });
        let issues = validate_args(&schema, &json!({ "items": [1, "x"] })).unwrap_err();
        assert_eq!(issues[0].path, "/items/1");
    }

    #[test]
    fn invalid_schema_is_an_issue_not_a_panic() {
        let schema = json!({ "type": "nonsense-type" });
        let issues = validate_args(&schema, &json!({})).unwrap_err();
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("invalid schema"));
    }

    #[test]
    fn root_issue_has_no_path_prefix() {
        let issue = ValidationIssue {
            path: String::new(),
            message: "boom".into(),
        };
        assert_eq!(issue.to_string(), "boom");
    }
}
