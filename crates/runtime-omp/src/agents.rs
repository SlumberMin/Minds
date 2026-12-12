//! Task-agent definitions are files owned by OMP. We read the same directories
//! OMP discovers at spawn time and toggle `task.disabledAgents` through its
//! CLI. We never write an agent file or invent a discovery order: project
//! overrides user, user overrides bundled, first name wins — the documented
//! OMP precedence (`docs/task-agent-discovery.md` in the runtime source).

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;

/// Bundled agents in OMP 19.4.6, verified against `omp agents unpack --json`.
/// Descriptions are Minds' display copy, not OMP fields — the authoritative
/// prompt stays inside the runtime. `tests/live_agents.rs` checks the name set
/// against a real unpack so an OMP upgrade cannot silently drift this list.
pub const BUNDLED_AGENTS: [(&str, &str); 5] = [
    ("reviewer", "代码审查与质量、安全分析"),
    ("scout", "只读代码库侦察"),
    ("security-reviewer", "安全专项审查"),
    ("sonic", "快速任务执行"),
    ("task", "通用任务执行"),
];

/// One agent as the settings page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSummary {
    pub name: String,
    pub description: String,
    /// `bundled` | `user` | `project`.
    pub source: String,
    pub file_path: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub model: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spawns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsSnapshot {
    pub agents: Vec<AgentSummary>,
    /// Names OMP refuses to spawn. They stay in `agents` so a toggle can turn
    /// them back on without rediscovering files.
    pub disabled: Vec<String>,
    /// Directories or files we could not read. One bad file never hides the rest.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentsError {
    NoRuntime(String),
    Rejected(String),
    Malformed(String),
}

impl std::fmt::Display for AgentsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuntime(message) => write!(f, "OMP 不可用：{message}"),
            Self::Rejected(message) => write!(f, "{message}"),
            Self::Malformed(message) => write!(f, "无法读取配置：{message}"),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Fields {
    name: String,
    description: String,
    tools: Vec<String>,
    model: Vec<String>,
    spawns: Vec<String>,
}

#[derive(Clone, Copy)]
enum ListKey {
    Tools,
    Model,
    Spawns,
    Other,
}

/// Read the small frontmatter surface we render. Everything else in the file
/// (`output`, `memory`, `prewalk`, …) is deliberately ignored: OMP owns those
/// semantics and we must not guess at them.
///
/// Only top-level keys count. Indented keys inside nested mappings such as
/// `output.properties.*.description` must not overwrite the agent's own
/// `description`.
fn parse_fields(content: &str) -> Result<Fields, ()> {
    let mut lines = content.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Err(());
    }

    let mut fields = Fields::default();
    let mut list = ListKey::Other;
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if let Some(stripped) = trimmed.strip_prefix('-') {
            let item = unquote(stripped);
            if !item.is_empty() {
                match list {
                    ListKey::Tools => fields.tools.push(item),
                    ListKey::Model => fields.model.push(item),
                    ListKey::Spawns => fields.spawns.push(item),
                    ListKey::Other => {}
                }
            }
            continue;
        }
        // Nested mapping keys are not agent fields.
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        list = match key {
            "tools" if value.is_empty() => ListKey::Tools,
            "model" if value.is_empty() => ListKey::Model,
            "spawns" if value.is_empty() => ListKey::Spawns,
            _ => ListKey::Other,
        };
        if value.is_empty() {
            continue;
        }
        match key {
            "name" => fields.name = unquote(value),
            "description" => fields.description = unquote(value),
            "tools" => fields.tools = inline_list(value),
            "model" => fields.model = inline_list(value),
            "spawns" => fields.spawns = inline_list(value),
            _ => {}
        }
    }

    if fields.name.is_empty() || fields.description.is_empty() {
        return Err(());
    }
    let lowered = fields.name.trim().to_ascii_lowercase();
    if lowered == "main" || lowered == "sub" {
        return Err(());
    }
    Ok(fields)
}

fn unquote(text: &str) -> String {
    let text = text.trim();
    if text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"'))
            || (text.starts_with('\'') && text.ends_with('\'')))
    {
        return text[1..text.len() - 1].to_string();
    }
    text.to_string()
}

/// OMP accepts CSV and YAML arrays for `tools` / `model` / `spawns`.
fn inline_list(value: &str) -> Vec<String> {
    let value = value.trim();
    let inner = value
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(value);
    inner
        .split(',')
        .map(unquote)
        .filter(|item| !item.is_empty())
        .collect()
}

fn from_file(path: &Path, content: &str, source: &str) -> Result<AgentSummary, ()> {
    let fields = parse_fields(content)?;
    Ok(AgentSummary {
        name: fields.name,
        description: fields.description,
        source: source.to_string(),
        file_path: path.to_string_lossy().into_owned(),
        tools: fields.tools,
        model: fields.model,
        spawns: fields.spawns,
    })
}

fn read_dir(
    dir: Option<&Path>,
    source: &str,
    agents: &mut Vec<AgentSummary>,
    seen: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) {
    let Some(dir) = dir else { return };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            warnings.push(format!("{}：{error}", dir.display()));
            return;
        }
    };

    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .collect();
    // OMP reads a directory in lexicographic filename order before dedup.
    paths.sort();

    for path in paths {
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) => {
                warnings.push(format!("{}：{error}", path.display()));
                continue;
            }
        };
        match from_file(&path, &content, source) {
            Ok(agent) => {
                if seen.insert(agent.name.clone()) {
                    agents.push(agent);
                }
            }
            Err(()) => warnings.push(format!(
                "{}：缺少 name/description 或使用了保留名",
                path.display()
            )),
        }
    }
}

/// Snapshot for the settings page. `project_dir` is `<workspace>/.omp/agents`,
/// `user_dir` is `<omp config dir>/agents`.
pub fn discover(
    user_dir: Option<&Path>,
    project_dir: Option<&Path>,
    disabled: Vec<String>,
) -> AgentsSnapshot {
    let mut agents = Vec::new();
    let mut seen = HashSet::new();
    let mut warnings = Vec::new();

    // First wins: project overrides user, user overrides bundled.
    read_dir(
        project_dir,
        "project",
        &mut agents,
        &mut seen,
        &mut warnings,
    );
    read_dir(user_dir, "user", &mut agents, &mut seen, &mut warnings);

    for (name, description) in BUNDLED_AGENTS {
        if seen.insert((*name).to_string()) {
            agents.push(AgentSummary {
                name: (*name).to_string(),
                description: (*description).to_string(),
                source: "bundled".to_string(),
                file_path: String::new(),
                tools: Vec::new(),
                model: Vec::new(),
                spawns: Vec::new(),
            });
        }
    }

    AgentsSnapshot {
        agents,
        disabled,
        warnings,
    }
}

/// Read `task.disabledAgents` from the fast config file. A malformed or
/// absent value means "nothing disabled", which is OMP's default too.
pub fn disabled_from(values: &[(String, serde_json::Value)]) -> Vec<String> {
    values
        .iter()
        .find(|(key, _)| key == "task.disabledAgents")
        .and_then(|(_, value)| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Replace the full disabled list through OMP's own config command.
pub fn set_disabled(executable: &Path, names: &[String]) -> Result<(), AgentsError> {
    let value =
        serde_json::to_string(names).map_err(|error| AgentsError::Malformed(error.to_string()))?;
    let mut command = std::process::Command::new(executable);
    minds_runtime::console::hide_window(&mut command);
    command
        .args(["config", "set", "task.disabledAgents", &value])
        .env("CI", "1");
    let output = crate::cli_output(&mut command)
        .map_err(|error| AgentsError::NoRuntime(error.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(AgentsError::Rejected(if stderr.is_empty() {
            stdout
        } else {
            stderr
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
