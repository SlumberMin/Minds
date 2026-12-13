use super::*;

#[test]
fn parses_the_shape_config_yml_actually_uses() {
    let text = "theme:\n  light: light\nmodel:\n  toolCallLoopGuard:\n    threshold: 5\n";
    let parsed = parse(text).expect("parses");
    let flat = flatten(&parsed);
    assert_eq!(
        flat,
        vec![
            ("theme.light".to_string(), serde_json::json!("light")),
            (
                "model.toolCallLoopGuard.threshold".to_string(),
                serde_json::json!(5)
            ),
        ]
    );
}

#[test]
fn recovers_scalar_types() {
    assert_eq!(scalar_to_json("true"), serde_json::json!(true));
    assert_eq!(scalar_to_json("false"), serde_json::json!(false));
    assert_eq!(scalar_to_json("42"), serde_json::json!(42));
    assert_eq!(scalar_to_json("0.5"), serde_json::json!(0.5));
    assert_eq!(scalar_to_json("yolo"), serde_json::json!("yolo"));
}

/// A version string must not become a number.
#[test]
fn keeps_a_version_like_scalar_as_text() {
    assert_eq!(scalar_to_json("1.5.0"), serde_json::json!("1.5.0"));
    assert_eq!(scalar_to_json("v19.4.6"), serde_json::json!("v19.4.6"));
}

#[test]
fn strips_comments_but_not_hashes_inside_values() {
    assert_eq!(strip_comment("key: value # note").trim(), "key: value");
    assert_eq!(strip_comment("key: 'a#b'"), "key: 'a#b'");
}

#[test]
fn handles_quoted_values() {
    let parsed = parse("name: \"my theme\"\n").expect("parses");
    assert_eq!(
        flatten(&parsed),
        vec![("name".to_string(), serde_json::json!("my theme"))]
    );
}

/// An empty file is a valid, empty configuration.
#[test]
fn an_empty_file_is_empty_not_invalid() {
    let parsed = parse("").expect("parses");
    assert!(flatten(&parsed).is_empty());
}

/// A block sequence is the shape OMP writes for list settings. Reading it
/// used to fail the whole file, so a configured ignore list looked empty
/// and the next toggle wrote back a one-item list, losing the rest.
#[test]
fn parses_block_sequences_as_json_arrays() {
    let parsed = parse("skills:\n  ignoredSkills:\n    - pdf\n    - xlsx\n").expect("parses");
    assert_eq!(
        flatten(&parsed),
        vec![(
            "skills.ignoredSkills".to_string(),
            serde_json::json!(["pdf", "xlsx"])
        )]
    );
}

/// This is the exact shape that used to read back as an empty list.
#[test]
fn a_standalone_list_setting_is_not_lost() {
    let text = "theme:\n  light: light\ntask:\n  disabledAgents:\n    - reviewer\n";
    let parsed = parse(text).expect("parses");
    let flat = flatten(&parsed);
    assert_eq!(
        flat,
        vec![
            ("theme.light".to_string(), serde_json::json!("light")),
            (
                "task.disabledAgents".to_string(),
                serde_json::json!(["reviewer"])
            ),
        ]
    );
}

/// Shapes this parser does not handle are reported, so the caller can ask
/// the CLI instead of showing a wrong value.
#[test]
fn refuses_shapes_it_cannot_represent() {
    assert!(parse("block: |\n  text\n").is_none());
    // A nested mapping under a list item is not a string-list setting.
    assert!(parse("list:\n  - key: value\n").is_none());
}

/// The exact read path the Skills/Agents pages use: the configured list
/// must survive from `config.yml` text to the domain's name vector.
#[test]
fn configured_list_settings_reach_the_domain_reader() {
    let text = "skills:\n  ignoredSkills:\n    - pdf\n    - xlsx\n";
    let values = flatten(&parse(text).expect("parses"));
    let ignored = crate::skills::ignored_from(&values);
    assert_eq!(ignored, vec!["pdf", "xlsx"]);
    let disabled = crate::agents::disabled_from(&values);
    // No agents list in this config; the important part is that reading
    // the file no longer fails wholesale and drops the skills list.
    assert!(disabled.is_empty());
}

#[test]
fn a_missing_file_yields_no_values() {
    let directory = std::env::temp_dir().join("minds-no-config-here");
    assert!(user_values(&directory).is_empty());
}
