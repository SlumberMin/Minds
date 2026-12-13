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
