//! Skill discovery through OMP's own CLI.
//!
//! We do not scan `~/.agents/skills` ourselves: OMP decides which directories
//! are active, applies project/global precedence and reports discovery warnings.
//! The only local read here is the ignored list from `config.yml`, which is the
//! same fast file read the settings page already uses.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// One skill as `omp skill list --json` reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub base_dir: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub hide: bool,
}

/// Everything the settings page needs, in one response.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsSnapshot {
    pub skills: Vec<SkillSummary>,
    /// Names the user has disabled; discovered skills stay in `skills` so a
    /// toggle can turn them back on without another discovery pass.
    pub ignored: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillsError {
    /// `omp` is not installed or not runnable.
    NoRuntime(String),
    /// The CLI refused the operation.
    Rejected(String),
    /// The output could not be understood.
    Malformed(String),
}

impl std::fmt::Display for SkillsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuntime(message) => write!(f, "OMP 不可用：{message}"),
            Self::Rejected(message) => write!(f, "{message}"),
            Self::Malformed(message) => write!(f, "无法读取技能列表：{message}"),
        }
    }
}

/// Parse `omp skill list --json`.
///
/// Unknown fields are ignored: the CLI's result shape grows with new sources,
/// and a stricter parser would break the page on an OMP upgrade. Entries with
/// no name are dropped — a nameless skill cannot be toggled or shown.
pub fn parse_list(raw: &str) -> Result<Vec<SkillSummary>, SkillsError> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw).map_err(|error| SkillsError::Malformed(error.to_string()))?;
    let list = parsed
        .get("skills")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| SkillsError::Malformed("expected a skills array".into()))?;

    Ok(list
        .iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?;
            if name.is_empty() {
                return None;
            }
            Some(SkillSummary {
                name: name.to_string(),
                description: item
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                file_path: item
                    .get("filePath")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                base_dir: item
                    .get("baseDir")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                source: item
                    .get("source")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                hide: item
                    .get("hide")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect())
}

/// Warning messages from the same response. OMP adds fields to warnings over
/// time; only `message` is contractual for display.
pub fn parse_warnings(raw: &str) -> Vec<String> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    parsed
        .get("warnings")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("message").and_then(serde_json::Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Ask OMP which skills a session in `cwd` would resolve.
pub fn list(executable: &Path, cwd: &Path) -> Result<Vec<SkillSummary>, SkillsError> {
    let raw = raw_list(executable, cwd)?;
    parse_list(&raw)
}

/// Raw CLI output, so warnings can be parsed from the same call.
fn raw_list(executable: &Path, cwd: &Path) -> Result<String, SkillsError> {
    let mut command = std::process::Command::new(executable);
    minds_runtime::console::hide_window(&mut command);
    command
        .args(["skill", "list", "--json"])
        .arg(cwd)
        .env("CI", "1");
    let output = crate::cli_output(&mut command)
        .map_err(|error| SkillsError::NoRuntime(error.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(SkillsError::Rejected(if stderr.is_empty() {
            stdout
        } else {
            stderr
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Snapshot including OMP's warnings, from one CLI call.
pub fn snapshot(
    executable: &Path,
    cwd: &Path,
    ignored: Vec<String>,
) -> Result<SkillsSnapshot, SkillsError> {
    let raw = raw_list(executable, cwd)?;
    Ok(SkillsSnapshot {
        skills: parse_list(&raw)?,
        ignored,
        warnings: parse_warnings(&raw),
    })
}

/// Disable or re-enable skills through OMP's own config command.
///
/// The value is a JSON array because that is how the registry parses an array
/// setting; building it here keeps the renderer from having to know the CLI's
/// wire format. The CLI owns the layered config and every field a newer OMP
/// version adds, so we never write `config.yml` directly.
pub fn set_ignored(executable: &Path, names: &[String]) -> Result<(), SkillsError> {
    let value =
        serde_json::to_string(names).map_err(|error| SkillsError::Malformed(error.to_string()))?;
    let mut command = std::process::Command::new(executable);
    minds_runtime::console::hide_window(&mut command);
    command
        .args(["config", "set", "skills.ignoredSkills", &value])
        .env("CI", "1");
    let output = crate::cli_output(&mut command)
        .map_err(|error| SkillsError::NoRuntime(error.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(SkillsError::Rejected(if stderr.is_empty() {
            stdout
        } else {
            stderr
        }));
    }
    Ok(())
}

/// Read `skills.ignoredSkills` from the user's config file without a CLI call.
/// A malformed or absent value means "nothing ignored", which is the runtime
/// default too.
pub fn ignored_from(values: &[(String, serde_json::Value)]) -> Vec<String> {
    values
        .iter()
        .find(|(key, _)| key == "skills.ignoredSkills")
        .and_then(|(_, value)| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{
        "skills": [
            {
                "name": "pdf",
                "description": "Work with PDF files",
                "filePath": "C:\\skills\\pdf\\SKILL.md",
                "baseDir": "C:\\skills\\pdf",
                "source": "user",
                "hide": false,
                "futureField": 42
            },
            { "name": "minimal" },
            { "description": "nameless entry" }
        ],
        "warnings": [
            { "message": "broken skill: missing frontmatter", "skill": "broken" },
            { "other": "no message" }
        ]
    }"#;

    #[test]
    fn parses_the_real_result_shape_and_drops_nameless_entries() {
        let skills = parse_list(LIST).expect("parses");
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, "pdf");
        assert_eq!(skills[0].source, "user");
        assert!(!skills[0].hide);
        assert_eq!(skills[1].name, "minimal");
        assert!(skills[1].description.is_empty());
        assert!(!skills[1].hide);
    }

    #[test]
    fn warnings_only_take_messages() {
        assert_eq!(
            parse_warnings(LIST),
            vec!["broken skill: missing frontmatter".to_string()]
        );
    }

    #[test]
    fn rejects_output_without_a_skills_array() {
        let error = parse_list(r#"{"warnings":[]}"#).expect_err("missing skills");
        assert!(matches!(error, SkillsError::Malformed(_)));
    }

    #[test]
    fn malformed_json_is_reported_not_panicked() {
        assert!(matches!(parse_list("nope"), Err(SkillsError::Malformed(_))));
    }

    #[test]
    fn reads_ignored_names_from_user_values() {
        let values = vec![
            ("theme.light".to_string(), serde_json::json!("dark")),
            (
                "skills.ignoredSkills".to_string(),
                serde_json::json!(["pdf", "xlsx"]),
            ),
        ];
        assert_eq!(ignored_from(&values), vec!["pdf", "xlsx"]);
    }

    #[test]
    fn absent_or_wrong_type_means_nothing_ignored() {
        assert!(ignored_from(&[]).is_empty());
        let values = vec![("skills.ignoredSkills".to_string(), serde_json::json!("pdf"))];
        assert!(ignored_from(&values).is_empty());
    }
}
