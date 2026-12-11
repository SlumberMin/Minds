//! Layered reasoning policy for Minds (ADR-0019).
//!
//! Five prompt layers: L1 identity and L2 style/prefs already exist in the
//! personality system; L3 is project context; L4 is the per-task reasoning
//! policy plus the task contract; L5 is per-turn context. This crate owns
//! L4: it classifies a submission into a [`TaskKind`] by rules, resolves the
//! policy for that kind, and renders the contract that gets prepended to the
//! first user message (Q1). It never writes into the runtime's own config
//! directory.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// What kind of task the user asked for. Drives which policy file applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskKind {
    Explore,
    Implement,
    Debug,
    Refactor,
    Review,
    Docs,
    Ops,
}

impl TaskKind {
    pub const ALL: [TaskKind; 7] = [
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

/// The per-task contract (L4). Rendered as a structured block prepended to
/// the first user message so it certainly takes effect (Q1-A), and also
/// retrievable via the `policy.get` host tool (Q1-B).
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

impl TaskContract {
    /// Render the contract as the `<task-contract>` block described in §5.3.
    pub fn render_block(&self) -> String {
        let mut out = String::from("<task-contract>\n");
        out.push_str(&format!("任务类型：{}\n", self.kind.as_str()));
        out.push_str(&format!("目标：{}\n", self.goal));
        if !self.acceptance.is_empty() {
            out.push_str("完成前必须有证据的声明：");
            out.push_str(&self.acceptance.join("、"));
            out.push('\n');
        }
        for c in &self.constraints {
            out.push_str(&format!("约束：{c}\n"));
        }
        if self.budget.tool_calls > 0 {
            out.push_str(&format!("工具调用预算：{} 次\n", self.budget.tool_calls));
        }
        if self.budget.minutes > 0 {
            out.push_str(&format!("时间预算：{} 分钟\n", self.budget.minutes));
        }
        out.push_str("</task-contract>");
        out
    }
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
    /// Reasoning policy body (base rules + kind rules), for injection.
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

    /// Resolve the policy for a user submission. `explicit` wins; otherwise
    /// keyword rules run (Q9-A: no LLM classification).
    pub fn resolve(&self, goal: &str, explicit: Option<TaskKind>) -> PolicyBundle {
        let kind = explicit.unwrap_or_else(|| classify(goal, &self.config));
        let policy = self.kind_policy(kind);
        let mut task_layer = self.body("_base.md");
        if let Some(p) = policy {
            let body = self.body(&p.file);
            if !body.is_empty() {
                if !task_layer.is_empty() && !task_layer.ends_with('\n') {
                    task_layer.push('\n');
                }
                task_layer.push_str(&body);
            }
        }
        let contract = TaskContract {
            kind,
            goal: goal.trim().to_string(),
            acceptance: policy.map_or_else(Vec::new, |p| p.acceptance.clone()),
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

/// Rule-based task classification: explicit topic keywords first, then the
/// per-kind keyword lists from policy.toml, then a default.
pub(crate) fn classify(goal: &str, config: &PolicyConfig) -> TaskKind {
    let text = goal.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&[
        "报错", "出错", "失败", "崩溃", "异常", "bug", "error", "crash", "fix ",
    ]) {
        return TaskKind::Debug;
    }
    if has(&["重构", "refactor", "整理代码"]) {
        return TaskKind::Refactor;
    }
    if has(&["审查", "看看有没有问题", "review", "检查一下有没有问题"]) {
        return TaskKind::Review;
    }
    if has(&["文档", "写说明", "readme", "注释"]) {
        return TaskKind::Docs;
    }
    if has(&["配置", "部署", "打包", "环境", "config", "deploy"]) {
        return TaskKind::Ops;
    }
    if has(&[
        "哪里",
        "如何",
        "怎么实现",
        "为什么",
        "找一下",
        "解释",
        "区别",
    ]) {
        return TaskKind::Explore;
    }
    for kind in TaskKind::ALL {
        if let Some(p) = config.kind.get(kind.as_str())
            && p.keywords.iter().any(|k| text.contains(&k.to_lowercase()))
        {
            return kind;
        }
    }
    TaskKind::Implement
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
                !bundle.contract.acceptance.is_empty(),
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
    fn contract_block_lists_acceptance_and_budget() {
        let resolver = PolicyResolver::embedded();
        let bundle = resolver.resolve("修测试", Some(TaskKind::Debug));
        let block = bundle.contract.render_block();
        assert!(block.starts_with("<task-contract>"));
        assert!(block.contains("BehaviorReproduced"));
        assert!(block.contains("工具调用预算"));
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
        assert!(bundle.task_layer.contains("base rules"));
        assert!(bundle.task_layer.contains("debug rules"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
