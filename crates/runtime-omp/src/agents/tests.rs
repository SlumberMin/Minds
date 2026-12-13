use super::*;

const DEFINITION: &str = r#"---
name: reviewer
description: Review a change for correctness
tools:
  - read
  - bash
model:
  - "@slow"
spawns: [scout]
output:
  properties:
    verdict:
      metadata:
        description: Should not overwrite the agent description
---

Review the assigned change.
"#;

#[test]
fn parses_the_fields_we_display() {
    let fields = parse_fields(DEFINITION).expect("parses");
    assert_eq!(fields.name, "reviewer");
    assert_eq!(fields.description, "Review a change for correctness");
    assert_eq!(fields.tools, vec!["read", "bash"]);
    assert_eq!(fields.model, vec!["@slow"]);
    assert_eq!(fields.spawns, vec!["scout"]);
}

#[test]
fn nested_mapping_does_not_overwrite_description() {
    let fields = parse_fields(DEFINITION).expect("parses");
    assert_ne!(
        fields.description,
        "Should not overwrite the agent description"
    );
}

#[test]
fn accepts_inline_csv_and_quoted_scalars() {
    let fields = parse_fields(
        "---\nname: \"scout\"\ndescription: 'Fast scan'\ntools: [read, grep]\n---\nbody\n",
    )
    .expect("parses");
    assert_eq!(fields.name, "scout");
    assert_eq!(fields.description, "Fast scan");
    assert_eq!(fields.tools, vec!["read", "grep"]);
}

#[test]
fn rejects_missing_frontmatter_and_reserved_names() {
    assert!(parse_fields("no frontmatter").is_err());
    assert!(parse_fields("---\nname: main\ndescription: x\n---\n").is_err());
    assert!(parse_fields("---\nname: Sub\ndescription: x\n---\n").is_err());
    assert!(parse_fields("---\nname: x\n---\n").is_err());
}

#[test]
fn project_definition_wins_over_user_and_bundled() {
    let root = std::env::temp_dir().join(format!("minds_agents_test_{}", std::process::id()));
    let project = root.join("project");
    let user = root.join("user");
    std::fs::create_dir_all(&project).expect("create project dir");
    std::fs::create_dir_all(&user).expect("create user dir");
    std::fs::write(
        project.join("reviewer.md"),
        "---\nname: reviewer\ndescription: project override\n---\n",
    )
    .expect("write project agent");
    std::fs::write(
        user.join("reviewer.md"),
        "---\nname: reviewer\ndescription: user version\n---\n",
    )
    .expect("write user agent");
    std::fs::write(
        user.join("custom.md"),
        "---\nname: custom\ndescription: my agent\n---\n",
    )
    .expect("write custom agent");
    std::fs::write(user.join("broken.md"), "not an agent").expect("write broken agent");

    let snapshot = discover(Some(&user), Some(&project), vec!["task".to_string()]);
    let reviewer = snapshot
        .agents
        .iter()
        .find(|agent| agent.name == "reviewer")
        .expect("reviewer");
    assert_eq!(reviewer.description, "project override");
    assert_eq!(reviewer.source, "project");
    assert!(snapshot.agents.iter().any(|agent| agent.name == "custom"));
    assert_eq!(
        snapshot
            .agents
            .iter()
            .filter(|agent| agent.name == "reviewer")
            .count(),
        1
    );
    assert_eq!(snapshot.agents.len(), BUNDLED_AGENTS.len() + 1);
    assert_eq!(snapshot.disabled, vec!["task".to_string()]);
    assert_eq!(snapshot.warnings.len(), 1);

    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn bundled_agents_are_present_without_any_files() {
    let snapshot = discover(None, None, Vec::new());
    assert_eq!(snapshot.agents.len(), BUNDLED_AGENTS.len());
    assert!(snapshot.warnings.is_empty());
    assert!(
        snapshot
            .agents
            .iter()
            .all(|agent| agent.source == "bundled")
    );
}

#[test]
fn reads_disabled_names_from_user_values() {
    let values = vec![
        ("theme.light".to_string(), serde_json::json!("dark")),
        (
            "task.disabledAgents".to_string(),
            serde_json::json!(["scout", "task"]),
        ),
    ];
    assert_eq!(disabled_from(&values), vec!["scout", "task"]);
}

#[test]
fn absent_or_wrong_type_means_nothing_disabled() {
    assert!(disabled_from(&[]).is_empty());
    let values = vec![(
        "task.disabledAgents".to_string(),
        serde_json::json!("scout"),
    )];
    assert!(disabled_from(&values).is_empty());
}
