//! Shared policy used by desktop sessions and isolated evaluation.
//! The stable prompt, per-task guidance, and raw request are disjoint.
mod classify;
mod prepare;
use classify::classify;
pub use prepare::{ADDED_BUDGET, Prepared, is_passthrough};

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// What kind of task the user asked for. Drives which policy file applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskKind {
    General,
    Explore,
    Implement,
    Debug,
    Refactor,
    Review,
    Docs,
    Ops,
}

impl TaskKind {
    pub const ALL: [TaskKind; 8] = [
        TaskKind::General,
        TaskKind::Explore,
        TaskKind::Implement,
        TaskKind::Debug,
        TaskKind::Refactor,
        TaskKind::Review,
        TaskKind::Docs,
        TaskKind::Ops,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TaskKind::General => "general",
            TaskKind::Explore => "explore",
            TaskKind::Implement => "implement",
            TaskKind::Debug => "debug",
            TaskKind::Refactor => "refactor",
            TaskKind::Review => "review",
            TaskKind::Docs => "docs",
            TaskKind::Ops => "ops",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// Completion budget for one task. Zero means "unbounded".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Budget {
    #[serde(default)]
    pub tool_calls: u32,
    #[serde(default)]
    pub minutes: u32,
}

/// Internal acceptance and budget metadata. Never duplicate the raw goal on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskContract {
    pub kind: TaskKind,
    pub goal: String,
    /// Claims that must hold before the task may be reported done. Names
    /// match `minds-verification`'s claim kinds.
    #[serde(default)]
    pub acceptance: Vec<String>,
    #[serde(default)]
    pub constraints: Vec<String>,
    #[serde(default)]
    pub budget: Budget,
    #[serde(default)]
    pub skills: Vec<String>,
}

/// One policy file plus its contract defaults, loaded from `policy.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct KindPolicy {
    file: String,
    #[serde(default)]
    acceptance: Vec<String>,
    #[serde(default)]
    budget: Budget,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    keywords: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct PolicyConfig {
    #[serde(default)]
    kind: HashMap<String, KindPolicy>,
}

/// Resolved L4 content for one submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyBundle {
    /// Task-specific delta only. The base rules are rendered once at launch.
    pub task_layer: String,
    pub contract: TaskContract,
}

/// A resolved set of policies backed by files on disk.
#[derive(Debug, Clone)]
pub struct PolicyResolver {
    dir: std::path::PathBuf,
    config: PolicyConfig,
}

impl PolicyResolver {
    /// Load `policy.toml` from `dir` and remember the directory for bodies.
    pub fn load(dir: &Path) -> Result<Self, PolicyError> {
        let text = std::fs::read_to_string(dir.join("policy.toml"))
            .map_err(|e| PolicyError::Io(e.to_string()))?;
        let config: PolicyConfig =
            toml::from_str(&text).map_err(|e| PolicyError::Parse(e.to_string()))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            config,
        })
    }

    /// Built-in default policy set (embedded files), used when the user has
    /// no policies directory of their own.
    pub fn embedded() -> Self {
        Self {
            dir: std::path::PathBuf::new(),
            config: toml::from_str(EMBEDDED_TOML).expect("embedded policy.toml parses"),
        }
    }

    fn kind_policy(&self, kind: TaskKind) -> Option<&KindPolicy> {
        self.config.kind.get(kind.as_str())
    }

    fn body(&self, file: &str) -> String {
        if self.dir.as_os_str().is_empty() {
            embedded_body(file).unwrap_or_default()
        } else {
            std::fs::read_to_string(self.dir.join(file)).unwrap_or_default()
        }
    }

    pub fn stable_prefix(&self) -> String {
        self.body("_base.md").trim().to_owned()
    }

    pub fn resolve(&self, goal: &str, explicit: Option<TaskKind>) -> PolicyBundle {
        let kind = explicit.unwrap_or_else(|| classify(goal, &self.config));
        let policy = self.kind_policy(kind);
        let task_layer = policy
            .map(|p| self.body(&p.file).trim().to_owned())
            .unwrap_or_default();
        let contract = TaskContract {
            kind,
            goal: goal.trim().to_string(),
            acceptance: if matches!(
                kind,
                TaskKind::Review | TaskKind::Explore | TaskKind::General
            ) {
                Vec::new()
            } else {
                policy.map_or_else(Vec::new, |p| p.acceptance.clone())
            },
            constraints: Vec::new(),
            budget: policy.map_or_default(|p| p.budget),
            skills: policy.map_or_else(Vec::new, |p| p.skills.clone()),
        };
        PolicyBundle {
            task_layer,
            contract,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PolicyError {
    #[error("policy io: {0}")]
    Io(String),
    #[error("policy parse: {0}")]
    Parse(String),
}

const EMBEDDED_TOML: &str = include_str!("../policies/policy.toml");

fn embedded_body(file: &str) -> Option<String> {
    let embedded = [
        ("_base.md", include_str!("../policies/_base.md")),
        ("general.md", include_str!("../policies/general.md")),
        ("explore.md", include_str!("../policies/explore.md")),
        ("implement.md", include_str!("../policies/implement.md")),
        ("debug.md", include_str!("../policies/debug.md")),
        ("refactor.md", include_str!("../policies/refactor.md")),
        ("review.md", include_str!("../policies/review.md")),
        ("docs.md", include_str!("../policies/docs.md")),
        ("ops.md", include_str!("../policies/ops.md")),
    ];
    embedded
        .into_iter()
        .find(|(name, _)| *name == file)
        .map(|(_, body)| body.to_string())
}

/// The default policies directory under Minds' own data dir (not `~/.omp`).
pub fn default_policies_dir(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("policies")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_policy_file() {
        let resolver = PolicyResolver::embedded();
        for kind in TaskKind::ALL {
            let bundle = resolver.resolve("做点什么", Some(kind));
            assert_eq!(bundle.contract.kind, kind);
            assert!(
                !bundle.task_layer.trim().is_empty(),
                "{kind:?} 与 base 不应为空"
            );
            assert!(
                bundle.contract.acceptance.is_empty()
                    == matches!(
                        kind,
                        TaskKind::General | TaskKind::Explore | TaskKind::Review
                    ),
                "{kind:?} 应有默认声明"
            );
        }
    }

    #[test]
    fn classification_prefers_strong_signals() {
        let resolver = PolicyResolver::embedded();
        assert_eq!(
            resolver
                .resolve("这个测试报错了，帮我修一下", None)
                .contract
                .kind,
            TaskKind::Debug
        );
        assert_eq!(
            resolver
                .resolve("这段代码哪里被调用了？", None)
                .contract
                .kind,
            TaskKind::Explore
        );
        assert_eq!(
            resolver
                .resolve("给登录页加一个验证码输入框", None)
                .contract
                .kind,
            TaskKind::Implement
        );
    }

    #[test]
    fn stable_is_not_a_default_task() {
        let r = PolicyResolver::embedded();
        assert_eq!(
            r.stable_prefix(),
            include_str!("../policies/_base.md").trim()
        );
        assert!(
            !r.stable_prefix()
                .contains(include_str!("../policies/implement.md").trim())
        );
        assert!(r.resolve("审查", None).contract.acceptance.is_empty());
    }

    #[test]
    fn load_from_disk_roundtrip() {
        let dir = std::env::temp_dir().join(format!("minds-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("policy.toml"), EMBEDDED_TOML).expect("toml");
        std::fs::write(dir.join("_base.md"), "base rules").expect("base");
        std::fs::write(dir.join("debug.md"), "debug rules").expect("debug");
        let resolver = PolicyResolver::load(&dir).expect("load");
        let bundle = resolver.resolve("修 bug", Some(TaskKind::Debug));
        assert_eq!(resolver.stable_prefix(), "base rules");
        assert_eq!(bundle.task_layer, "debug rules");
        assert!(bundle.task_layer.contains("debug rules"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
