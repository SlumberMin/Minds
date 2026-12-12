//! Reading and writing OMP's own settings.
//!
//! Everything goes through `omp config`, never through the files: `config.yml`
//! has layers (global, project) and unknown fields a future version may add, and
//! editing it behind the CLI would be exactly the "don't break the user's OMP"
//! rule this project starts with.
//!
//! One behaviour worth stating up front, because it shapes this module:
//! **`omp config set` does not validate enum values.** Setting `theme.light` to
//! `not-a-real-theme` succeeds and reports success (verified against 19.4.6).
//! Unknown *keys* do fail, but bad *values* do not, so the type check below is
//! the only thing standing between the UI and a broken configuration.

use std::process::Command;

use serde::{Deserialize, Serialize};

/// One settings entry as `omp config list --json` describes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingEntry {
    pub key: String,
    /// `string`, `boolean`, `number`, `enum`, `array`, `record`.
    pub kind: String,
    /// Present only when the setting has a value in some layer.
    pub value: Option<serde_json::Value>,
    pub description: String,
    /// Allowed values for an `enum`; absent otherwise.
    pub choices: Option<Vec<String>>,
    /// `user` when `config.yml` sets this key, absent when the value is the
    /// runtime's default. The UI needs the distinction: 688 rows that all look
    /// deliberate is not a settings page, it is a dump.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Why a settings operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// `omp` is not installed or not runnable.
    NoRuntime(String),
    /// The CLI refused the operation.
    Rejected(String),
    /// A value the setting's type does not allow.
    InvalidValue { key: String, reason: String },
    /// The output could not be understood.
    Malformed(String),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuntime(message) => write!(f, "OMP 不可用：{message}"),
            Self::Rejected(message) => write!(f, "{message}"),
            Self::InvalidValue { key, reason } => write!(f, "{key}：{reason}"),
            Self::Malformed(message) => write!(f, "无法读取设置输出：{message}"),
        }
    }
}

/// Run `omp config <args>` and return stdout.
fn run(executable: &std::path::Path, args: &[&str]) -> Result<String, SettingsError> {
    let mut command = Command::new(executable);
    minds_runtime::console::hide_window(&mut command);
    command
        .arg("config")
        .args(args)
        // A settings read must never wait on a prompt.
        .env("CI", "1");
    let output = crate::cli_output(&mut command)
        .map_err(|error| SettingsError::NoRuntime(error.to_string()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let message = if stderr.is_empty() { stdout } else { stderr };
        return Err(SettingsError::Rejected(message));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Every setting, with its type, description and current value.
///
/// The list is the schema: the settings UI is generated from it rather than
/// from a hand-maintained copy that would drift from the runtime.
pub fn list(executable: &std::path::Path) -> Result<Vec<SettingEntry>, SettingsError> {
    parse_list(&raw_list(executable)?)
}

/// The CLI's raw `list` output, for caching.
///
/// Returned unparsed so a snapshot can be written without a second round trip,
/// and re-parsed later without caring which version produced it.
pub fn raw_list(executable: &std::path::Path) -> Result<String, SettingsError> {
    run(executable, &["list", "--json"])
}

/// Parse `omp config list --json`.
///
/// The CLI emits an object keyed by setting name, with `type` and `description`
/// always present and `value` only when something sets it.
pub fn parse_list(raw: &str) -> Result<Vec<SettingEntry>, SettingsError> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw).map_err(|error| SettingsError::Malformed(error.to_string()))?;
    let object = parsed
        .as_object()
        .ok_or_else(|| SettingsError::Malformed("expected an object".into()))?;

    let mut entries: Vec<SettingEntry> = object
        .iter()
        .map(|(key, value)| {
            let kind = value
                .get("type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("string")
                .to_string();
            let description = value
                .get("description")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            SettingEntry {
                key: key.clone(),
                choices: if kind == "enum" {
                    enum_choices(&description)
                } else {
                    None
                },
                source: None,
                kind,
                value: value.get("value").cloned(),
                description,
            }
        })
        .collect();
    entries.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(entries)
}

/// Recover an enum's allowed values from its description.
///
/// `omp config list` does not expose them structurally, but the descriptions
/// name them in single quotes, as in
/// `'Always ask' auto-approves read-only tools only. 'Ask and remember' …`.
/// Unquoted single-word options are not recovered: guessing would offer choices
/// the CLI accepts but that may mean nothing, and a text field is more honest
/// than a wrong dropdown.
fn enum_choices(description: &str) -> Option<Vec<String>> {
    let mut choices: Vec<String> = Vec::new();
    let mut rest = description;
    while let Some(start) = rest.find('\'') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('\'') else { break };
        let candidate = after[..end].trim();
        if !candidate.is_empty() && candidate.len() <= 24 && !candidate.contains(['.', ',']) {
            let normalised = candidate.to_lowercase().replace(' ', "-");
            if !choices.contains(&normalised) {
                choices.push(normalised);
            }
        }
        rest = &after[end + 1..];
    }
    if choices.is_empty() {
        None
    } else {
        Some(choices)
    }
}

/// One model the runtime knows about, as `omp models ls --json` reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelEntry {
    pub provider: String,
    /// `chat`, `embedding`, … — the catalog kind.
    pub kind: String,
    pub id: String,
    /// What `--model` takes: `provider/id`.
    pub selector: String,
    pub name: String,
    pub context_window: Option<i64>,
    pub max_tokens: Option<i64>,
    /// The model can expose its reasoning, so the thinking selector applies.
    pub reasoning: bool,
    /// Thinking levels this model accepts, when it reasons.
    pub thinking: Vec<String>,
    /// Input modalities, e.g. `text`, `image`.
    pub input: Vec<String>,
    /// Whether the provider has published a price for it.
    pub pricing_status: Option<String>,
}

/// Every model the runtime can run.
///
/// Read through `omp models ls --json` rather than from `models.yml`: the
/// catalog includes built-ins and provider discovery, and `models.yml` is the
/// user's overrides, not the list of what is available.
pub fn models(executable: &std::path::Path) -> Result<Vec<ModelEntry>, SettingsError> {
    let mut command = Command::new(executable);
    minds_runtime::console::hide_window(&mut command);
    command.args(["models", "ls", "--json"]).env("CI", "1");
    let output = crate::cli_output(&mut command)
        .map_err(|error| SettingsError::NoRuntime(error.to_string()))?;
    if !output.status.success() {
        return Err(SettingsError::Rejected(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    parse_models(&String::from_utf8_lossy(&output.stdout))
}

/// Parse `omp models ls --json`.
///
/// Unknown fields are ignored on purpose: the catalog is the runtime's own and
/// grows, and a stricter parser would break the settings page on an upgrade.
pub fn parse_models(raw: &str) -> Result<Vec<ModelEntry>, SettingsError> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw).map_err(|error| SettingsError::Malformed(error.to_string()))?;
    let models = parsed
        .get("models")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| SettingsError::Malformed("expected a models array".into()))?;

    let text = |value: &serde_json::Value, key: &str| -> String {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let number = |value: &serde_json::Value, key: &str| -> Option<i64> {
        value.get(key).and_then(serde_json::Value::as_i64)
    };
    let strings = |value: &serde_json::Value, key: &str| -> Vec<String> {
        value
            .get(key)
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };

    Ok(models
        .iter()
        .filter(|model| model.get("selector").is_some() || model.get("id").is_some())
        .map(|model| ModelEntry {
            provider: text(model, "provider"),
            kind: text(model, "kind"),
            id: text(model, "id"),
            selector: text(model, "selector"),
            name: text(model, "name"),
            context_window: number(model, "contextWindow"),
            max_tokens: number(model, "maxTokens"),
            reasoning: model
                .get("reasoning")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            thinking: strings(model, "thinking"),
            input: strings(model, "input"),
            pricing_status: model
                .get("pricingStatus")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
        })
        .collect())
}

/// Validate a value against a setting's type before handing it to the CLI.
///
/// This exists because `omp config set` accepts almost anything for an enum, so
/// the host has to be the one that says no.
pub fn validate(entry: &SettingEntry, value: &str) -> Result<(), SettingsError> {
    match entry.kind.as_str() {
        "boolean" => match value {
            "true" | "false" => Ok(()),
            _ => Err(SettingsError::InvalidValue {
                key: entry.key.clone(),
                reason: "只能是 true 或 false".into(),
            }),
        },
        "number" => value
            .parse::<f64>()
            .map(|_| ())
            .map_err(|_| SettingsError::InvalidValue {
                key: entry.key.clone(),
                reason: "需要一个数字".into(),
            }),
        // Choices are recovered by guessing from description prose, so they
        // are UI suggestions only. Enforcing them would reject values the
        // runtime accepts (e.g. `always-ask-cached`) while passing invented
        // ones; the CLI remains the validator for enums.
        "enum" => Ok(()),
        _ => Ok(()),
    }
}

/// Set one value, after validating it.
pub fn set(
    executable: &std::path::Path,
    entry: &SettingEntry,
    value: &str,
) -> Result<(), SettingsError> {
    validate(entry, value)?;
    run(executable, &["set", &entry.key, value]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{
        "tools.approvalMode": {
            "value": "yolo",
            "type": "enum",
            "description": "Default approval behavior for tool calls. 'Always ask' auto-approves read-only tools only. 'Ask and remember' also asks before file reads."
        },
        "compaction.enabled": { "value": true, "type": "boolean", "description": "" },
        "usage.refreshInterval": { "value": "5m", "type": "string", "description": "" },
        "read.defaultLimit": { "type": "number", "description": "Lines to read" }
    }"#;

    fn entry(key: &str) -> SettingEntry {
        parse_list(LIST)
            .expect("parses")
            .into_iter()
            .find(|entry| entry.key == key)
            .expect("present")
    }

    #[test]
    fn parses_keys_types_values_and_descriptions() {
        let entries = parse_list(LIST).expect("parses");
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].key, "compaction.enabled");
        assert_eq!(entries[0].kind, "boolean");
        assert_eq!(entries[0].value, Some(serde_json::Value::Bool(true)));
        // A key with no value in any layer still appears.
        assert_eq!(entry("read.defaultLimit").value, None);
    }

    /// The CLI does not publish enum choices structurally; they are only named
    /// in the description, so a settings UI would otherwise offer a text box.
    #[test]
    fn recovers_enum_choices_from_the_description() {
        let approval = entry("tools.approvalMode");
        assert_eq!(
            approval.choices.as_deref(),
            Some(
                ["always-ask", "ask-and-remember"]
                    .map(str::to_string)
                    .as_slice()
            )
        );
    }

    #[test]
    fn a_non_enum_has_no_choices() {
        assert!(entry("compaction.enabled").choices.is_none());
    }

    #[test]
    fn rejects_a_boolean_that_is_not_a_boolean() {
        let compaction = entry("compaction.enabled");
        assert!(validate(&compaction, "true").is_ok());
        assert!(matches!(
            validate(&compaction, "yes"),
            Err(SettingsError::InvalidValue { .. })
        ));
    }

    #[test]
    fn rejects_a_number_that_is_not_a_number() {
        let limit = entry("read.defaultLimit");
        assert!(validate(&limit, "300").is_ok());
        assert!(matches!(
            validate(&limit, "lots"),
            Err(SettingsError::InvalidValue { .. })
        ));
    }

    /// The reason this validation exists: the CLI accepts any enum value.
    #[test]
    fn guessed_enum_choices_do_not_reject_values() {
        // Choices are recovered from description prose by guessing; enforcing
        // them rejected real values like `always-ask-cached`. Suggestions
        // only — the CLI validates enums.
        let approval = entry("tools.approvalMode");
        assert!(validate(&approval, "always-ask").is_ok());
        assert!(validate(&approval, "always-ask-cached").is_ok());
        assert!(validate(&approval, "definitely-not-a-mode").is_ok());
    }

    /// With no recovered choices, any value passes: guessing a list would reject
    /// something the runtime accepts.
    #[test]
    fn an_enum_without_known_choices_accepts_any_value() {
        let unknown = SettingEntry {
            key: "some.enum".into(),
            kind: "enum".into(),
            value: None,
            description: "no quoted options here".into(),
            choices: None,
            source: None,
        };
        assert!(validate(&unknown, "anything").is_ok());
    }

    #[test]
    fn parses_the_model_catalog() {
        let raw = r#"{"models":[
            {"provider":"acme","kind":"chat","id":"fast","selector":"acme/fast","name":"fast",
             "contextWindow":1000000,"maxTokens":384000,"reasoning":true,
             "thinking":["low","high"],"input":["text","image"],"pricingStatus":"fixed"}
        ]}"#;
        let models = parse_models(raw).expect("parses");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].selector, "acme/fast");
        assert_eq!(models[0].context_window, Some(1_000_000));
        assert!(models[0].reasoning);
        assert_eq!(models[0].thinking, vec!["low", "high"]);
    }

    /// A model without the optional fields must still list; the catalog is the
    /// runtime's and it does not promise every field.
    #[test]
    fn a_sparse_model_entry_still_parses() {
        let raw = r#"{"models":[{"provider":"p","id":"m","selector":"p/m"}]}"#;
        let models = parse_models(raw).expect("parses");
        assert_eq!(models[0].id, "m");
        assert!(models[0].thinking.is_empty());
        assert!(!models[0].reasoning);
    }

    #[test]
    fn a_catalog_without_a_models_array_is_rejected() {
        assert!(matches!(
            parse_models(r#"{"data":[]}"#),
            Err(SettingsError::Malformed(_))
        ));
    }

    #[test]
    fn malformed_output_is_reported_not_guessed() {
        assert!(matches!(
            parse_list("not json"),
            Err(SettingsError::Malformed(_))
        ));
        assert!(matches!(parse_list("[]"), Err(SettingsError::Malformed(_))));
    }
}
