//! Schema validation — ensure tool arguments match the declared schema.
//!
//! Uses the `jsonschema` crate for JSON Schema 2020-12 validation. Error
//! messages are formatted to be model-readable: "parameter 'path' should be
//! string, received number".

use serde_json::Value;

/// Validate arguments against a JSON Schema.
///
/// Returns `Ok(())` if valid, or a list of human-readable error messages.
pub fn validate_args(schema: &Value, args: &Value) -> Result<(), Vec<String>> {
    let validator =
        jsonschema::validator_for(schema).map_err(|e| vec![format!("invalid schema: {e}")])?;

    let errors: Vec<String> = validator
        .iter_errors(args)
        .map(|error| format!("{}: {error}", error.instance_path))
        .collect();

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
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
        let args = json!({
            "path": "/some/file",
            "count": 5
        });
        assert!(validate_args(&schema, &args).is_ok());
    }

    #[test]
    fn missing_required_param() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            },
            "required": ["path"]
        });
        let args = json!({});
        let errors = validate_args(&schema, &args).unwrap_err();
        assert!(!errors.is_empty());
    }

    #[test]
    fn wrong_type_reported() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            }
        });
        let args = json!({
            "path": 123
        });
        let errors = validate_args(&schema, &args).unwrap_err();
        assert!(!errors.is_empty());
    }

    #[test]
    fn empty_object_passes_when_no_required() {
        let schema = json!({
            "type": "object",
            "properties": {
                "optional": { "type": "string" }
            }
        });
        let args = json!({});
        assert!(validate_args(&schema, &args).is_ok());
    }
}
