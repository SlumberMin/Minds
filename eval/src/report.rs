//! Only completed live turns produce this schema. Never store prompts,
//! credentials, assistant bodies, or a busy/error placeholder as an outcome.

use anyhow::{Context, Result, ensure};
use minds_intelligence_policy::{PolicyResolver, TaskKind};
use minds_runtime::domain::UsageReport;
use minds_runtime_omp::OmpAdapter;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

use crate::judge::{self, Verdict};
use crate::live::{self, Model, Observed};
use crate::proposal::{self, Criterion};
use crate::task::Task;

pub const MODE: &str = "isolated-policy-live";
pub const SCHEMA: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub schema: u32,
    pub mode: String,
    pub run_id: String,
    pub build_sha: Option<String>,
    pub build_dirty: Option<bool>,
    pub template_sha256: String,
    pub policy_sha256: String,
    pub verifier_sha256: String,
    pub environment: Environment,
    pub task_count: usize,
    pub repeat: usize,
    pub results: Vec<TaskResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub os: String,
    pub arch: String,
    pub proposal_execution: bool,
    pub omp: String,
    pub approval: String,
    pub flags: Vec<String>,
    pub timeout_seconds: u64,
    pub host_project: bool,
    pub host_gateway: bool,
    pub tools: Vec<String>,
    pub model: Model,
    // Normalized events provide model identity and thinking level but no
    // guaranteed immutable provider revision. Do not invent one from an alias.
    pub declared_model_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskResult {
    pub task_id: String,
    pub kind: TaskKind,
    pub routed_as: TaskKind,
    pub repetition: usize,
    pub task_sha256: String,
    pub prepared_sha256: String,
    pub answer_sha256: String,
    pub criterion: Criterion,
    pub verdict: Verdict,
    pub duration_ms: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub usage: Option<UsageReport>,
    pub session: live::Counts,
    pub stalls: usize,
}

pub fn digest(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn verifier_digest() -> String {
    digest(concat!(
        include_str!("judge.rs"),
        include_str!("proposal.rs"),
        include_str!("task.rs"),
        include_str!("controls.rs"),
        include_str!("live.rs"),
        include_str!("../controls.json")
    ))
}

pub fn validate_usage(usage: Option<&UsageReport>) -> Result<()> {
    if let Some(u) = usage {
        ensure!(
            [
                u.input_tokens,
                u.output_tokens,
                u.total_tokens,
                u.cache_write_tokens
            ]
            .iter()
            .all(|n| *n >= 0)
                && u.cache_read_tokens.is_none_or(|n| n >= 0)
                && [
                    u.cost.input,
                    u.cost.output,
                    u.cost.cache_read,
                    u.cost.cache_write,
                    u.cost.total
                ]
                .iter()
                .all(|c| c.is_finite() && *c >= 0.0),
            "用量或费用异常"
        );
    }
    Ok(())
}

fn policy_digest(policy: &PolicyResolver) -> Result<String> {
    let layers = TaskKind::ALL.map(|kind| {
        let bundle = policy.resolve("", Some(kind));
        (bundle.task_layer, bundle.contract)
    });
    Ok(digest(serde_json::to_vec(&(
        policy.stable_prefix(),
        layers,
    ))?))
}

impl Run {
    pub fn new(
        task_count: usize,
        repeat: usize,
        omp: String,
        model: Model,
        declared_model_version: Option<String>,
        policy_sha256: String,
    ) -> Self {
        Self {
            schema: SCHEMA,
            mode: MODE.into(),
            run_id: format!("{:032x}", fastrand::u128(..)),
            build_sha: option_env!("EVAL_BUILD_SHA").map(str::to_owned),
            build_dirty: option_env!("EVAL_BUILD_DIRTY").and_then(|s| s.parse().ok()),
            template_sha256: digest(OmpAdapter::MINDS_TEMPLATE),
            policy_sha256,
            verifier_sha256: verifier_digest(),
            environment: Environment {
                os: std::env::consts::OS.into(),
                arch: std::env::consts::ARCH.into(),
                proposal_execution: false,
                omp,
                approval: live::APPROVAL.as_str().into(),
                flags: live::FLAGS.iter().map(|s| s.to_string()).collect(),
                timeout_seconds: live::TIMEOUT.as_secs(),
                host_project: false,
                host_gateway: false,
                tools: vec![],
                model,
                declared_model_version,
            },
            task_count,
            repeat,
            results: vec![],
        }
    }
}

impl TaskResult {
    pub fn passed(&self) -> bool {
        self.verdict == Verdict::Pass
    }
}

pub fn run_live(tasks: &[Task], repeat: usize, policy: &PolicyResolver) -> Result<Run> {
    let live = live::Live::discover()?;
    let declared_version = std::env::var("MINDS_EVAL_MODEL_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty());
    if declared_version.is_none() {
        eprintln!("未声明 MINDS_EVAL_MODEL_VERSION，本次实跑只能单独查看，不能用于配对。");
    }
    collect(
        tasks,
        repeat,
        policy,
        &live.version,
        declared_version,
        |root, prefix, message| live.run(root, prefix, message),
    )
}

fn collect(
    tasks: &[Task],
    repeat: usize,
    policy: &PolicyResolver,
    omp_version: &str,
    declared_version: Option<String>,
    mut observe: impl FnMut(&Path, &str, &str) -> Result<Observed>,
) -> Result<Run> {
    let prefix = policy.stable_prefix();
    let policy_hash = policy_digest(policy)?;
    let mut run = None;
    for repetition in 1..=repeat {
        for task in tasks {
            let root = task.seed()?;
            let message = task.prepare(policy)?;
            let started = std::time::Instant::now();
            let Observed {
                model,
                answer,
                usage,
                session,
                stalls,
            } = observe(root.path(), &prefix, &message).with_context(|| {
                format!("{} 第 {repetition} 次，整轮未完成，不生成成绩", task.id)
            })?;
            let duration_ms = started.elapsed().as_millis() as u64;
            session.check()?;
            validate_usage(usage.as_ref())?;
            let report = run.get_or_insert_with(|| {
                Run::new(
                    tasks.len(),
                    repeat,
                    omp_version.to_owned(),
                    model.clone(),
                    declared_version.clone(),
                    policy_hash.clone(),
                )
            });
            ensure!(
                report.environment.model == model,
                "模型或思考等级发生变化，不能混合计分"
            );
            let verdict = judge::score(task, root.path(), &answer)?;
            ensure!(
                verdict != Verdict::WorkspaceChanged,
                "隔离任务工作区有写入，已中止实跑"
            );
            println!("  {} [{repetition}/{repeat}] {verdict:?}", task.id);
            report.results.push(TaskResult {
                task_id: task.id.clone(),
                kind: task.kind,
                routed_as: policy.resolve(&task.prompt, None).contract.kind,
                repetition,
                task_sha256: digest(serde_json::to_vec(task)?),
                prepared_sha256: digest(message),
                answer_sha256: digest(answer),
                criterion: proposal::criterion(task),
                verdict,
                duration_ms,
                usage,
                session,
                stalls,
            });
        }
    }
    run.context("没有完成的实跑")
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
