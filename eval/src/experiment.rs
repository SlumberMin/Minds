//! Pair task + repetition, then bootstrap across whole tasks. Repetitions
//! within a task are not independent observations of the benchmark population.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};

use crate::judge::Verdict;
use crate::report::{MODE, Run, SCHEMA, TaskResult, digest};
use crate::{proposal, report, task};

type Groups<'a> = BTreeMap<&'a str, Vec<&'a TaskResult>>;

fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn groups(run: &Run) -> Result<Groups<'_>> {
    ensure!(
        run.schema == SCHEMA && run.mode == MODE,
        "仅支持同版隔离策略实跑报告"
    );
    ensure!(
        hex(&run.run_id, 32)
            && run
                .build_sha
                .as_deref()
                .is_some_and(|s| hex(s, 40) || hex(s, 64))
            && run.build_dirty.is_some(),
        "缺少构建或运行标识"
    );
    for hash in [
        &run.template_sha256,
        &run.policy_sha256,
        &run.verifier_sha256,
    ] {
        ensure!(hex(hash, 64), "装配或判定器摘要无效");
    }
    ensure!(
        run.verifier_sha256 == report::verifier_digest(),
        "判定器与当前基准不一致"
    );
    let env = &run.environment;
    ensure!(
        env.declared_model_version
            .as_deref()
            .is_some_and(|v| !v.trim().is_empty()),
        "配对缺少模型版本（MINDS_EVAL_MODEL_VERSION）"
    );
    ensure!(
        [
            &env.model.id,
            &env.model.provider,
            &env.os,
            &env.arch,
            &env.omp
        ]
        .iter()
        .all(|s| !s.trim().is_empty()),
        "配对环境不完整"
    );
    ensure!(
        !env.proposal_execution
            && !env.host_project
            && !env.host_gateway
            && env.tools.is_empty()
            && env.approval == crate::live::APPROVAL.as_str()
            && env.flags == crate::live::FLAGS
            && env.timeout_seconds == crate::live::TIMEOUT.as_secs(),
        "隔离或审批参数不符"
    );
    ensure!(!run.results.is_empty() && run.repeat > 0, "不能比较空报告");
    ensure!(
        env.model.thinking.is_some() || env.model.thinking_levels.is_empty(),
        "可选思考等级的模型没有记录实际配置"
    );
    let fixtures = task::fixtures()?;
    let mut grouped: Groups<'_> = BTreeMap::new();
    for row in &run.results {
        ensure!(
            !matches!(row.verdict, Verdict::Unverified | Verdict::WorkspaceChanged),
            "存在待复核提案或工作区写入，不可推断通过率"
        );
        let task = fixtures.get(&row.task_id).context("缺少已知评测题")?;
        ensure!(
            row.kind == task.kind
                && row.criterion == proposal::criterion(task)
                && row.task_sha256 == digest(serde_json::to_vec(task)?),
            "题目或判据与当前基准不符"
        );
        ensure!(
            row.answer_sha256 != digest("") || row.verdict == Verdict::MissingAnswer,
            "空答判定不符"
        );
        row.session.check()?;
        report::validate_usage(row.usage.as_ref())?;
        for hash in [&row.task_sha256, &row.prepared_sha256, &row.answer_sha256] {
            ensure!(hex(hash, 64), "题目、装配或实答摘要无效");
        }
        grouped.entry(&row.task_id).or_default().push(row);
    }
    ensure!(grouped.len() == run.task_count, "记录题数与运行清单不符");
    for (id, rows) in &mut grouped {
        rows.sort_by_key(|r| r.repetition);
        ensure!(rows.len() == run.repeat, "{id} 重复次数不符");
        for (index, row) in rows.iter().enumerate() {
            ensure!(row.repetition == index + 1, "{id} 存在重复或遗漏的轮次");
            ensure!(
                row.task_sha256 == rows[0].task_sha256
                    && row.kind == rows[0].kind
                    && row.prepared_sha256 == rows[0].prepared_sha256
                    && row.routed_as == rows[0].routed_as,
                "{id} 同组题面或装配发生变化"
            );
        }
    }
    Ok(grouped)
}

pub struct Comparison {
    pub tasks: usize,
    pub baseline: f64,
    pub candidate: f64,
    pub interval: Option<(f64, f64)>,
}

pub fn compare(base: &Run, candidate: &Run) -> Result<Comparison> {
    let a = groups(base)?;
    let b = groups(candidate)?;
    ensure!(
        base.run_id != candidate.run_id,
        "不能将同一次实跑与自身配对"
    );
    ensure!(
        base.environment == candidate.environment,
        "模型、参数或环境不一致"
    );
    ensure!(
        base.repeat == candidate.repeat && a.len() == b.len(),
        "任务数或重复次数不一致"
    );
    let mut baseline = 0.0;
    let mut treatment = 0.0;
    let mut differences = Vec::new();
    let same_build = base.build_dirty == Some(false)
        && candidate.build_dirty == Some(false)
        && base.build_sha == candidate.build_sha;
    if same_build {
        ensure!(
            base.template_sha256 == candidate.template_sha256
                && base.policy_sha256 == candidate.policy_sha256,
            "相同干净构建的内置模板或策略不同"
        );
    }
    for (id, rows) in &a {
        let other = b.get(id).with_context(|| format!("缺少配对题 {id}"))?;
        ensure!(
            rows[0].kind == other[0].kind && rows[0].task_sha256 == other[0].task_sha256,
            "{id} 的标签、种子、题面或判定不一致"
        );
        if same_build {
            ensure!(
                rows[0].prepared_sha256 == other[0].prepared_sha256
                    && rows[0].routed_as == other[0].routed_as,
                "{id} 相同干净构建的分类或装配不同"
            );
        }
        let mut verdicts = BTreeMap::new();
        for row in rows.iter().chain(other) {
            let previous = verdicts.insert(&row.answer_sha256, row.verdict);
            ensure!(
                previous.is_none_or(|verdict| verdict == row.verdict),
                "{id} 同一实答出现不同判定"
            );
        }
        let rate = |group: &[&TaskResult]| {
            group.iter().filter(|row| row.passed()).count() as f64 / group.len() as f64
        };
        let before = rate(rows);
        let after = rate(other);
        baseline += before;
        treatment += after;
        differences.push(after - before);
    }
    Ok(Comparison {
        tasks: a.len(),
        baseline: baseline / a.len() as f64,
        candidate: treatment / a.len() as f64,
        interval: bootstrap(&differences),
    })
}

fn bootstrap(differences: &[f64]) -> Option<(f64, f64)> {
    if differences.len() < 2 {
        return None;
    }
    let mut rng = fastrand::Rng::with_seed(34);
    let mut samples = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let sum: f64 = (0..differences.len())
            .map(|_| differences[rng.usize(..differences.len())])
            .sum();
        samples.push(sum / differences.len() as f64);
    }
    samples.sort_by(f64::total_cmp);
    Some((samples[249], samples[9749]))
}

pub fn print(base: &Run, candidate: &Run) -> Result<()> {
    let report = compare(base, candidate)?;
    for (name, run) in [("基线", base), ("候选", candidate)] {
        println!(
            "{name} 构建 {}{}，模板 {}，策略 {}",
            run.build_sha.as_deref().unwrap_or_default(),
            if run.build_dirty == Some(true) {
                "（有未提交改动）"
            } else {
                ""
            },
            run.template_sha256,
            run.policy_sha256
        );
    }
    println!(
        "{} 题，每题 {} 次，静态符合率配对均值 {:.1}% → {:.1}%，差 {:+.1} 个百分点",
        report.tasks,
        base.repeat,
        report.baseline * 100.0,
        report.candidate * 100.0,
        (report.candidate - report.baseline) * 100.0
    );
    if let Some((low, high)) = report.interval {
        println!(
            "按题重采样 95% 区间 [{:+.1}, {:+.1}] 个百分点",
            low * 100.0,
            high * 100.0
        );
    }
    if report.tasks < 30 || base.repeat < 3 {
        println!("任务少于 30 或每题少于 3 次，结果仅供描述。");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::Model;
    use minds_intelligence_policy::TaskKind;

    fn sample() -> Run {
        let model = Model {
            provider: "test".into(),
            id: "fake".into(),
            name: "fixture".into(),
            thinking: None,
            thinking_levels: vec![],
        };
        let mut run = Run::new(
            2,
            2,
            "19.6.0".into(),
            model,
            Some("v1".into()),
            digest("policy"),
        );
        run.build_sha = Some("a".repeat(40));
        run.build_dirty = Some(false);
        let fixtures = task::fixtures().unwrap();
        for repetition in [1, 2] {
            for task in ["debug-null", "debug-exit"] {
                run.results.push(TaskResult {
                    task_id: task.into(),
                    kind: TaskKind::Debug,
                    routed_as: TaskKind::Debug,
                    repetition,
                    task_sha256: digest(serde_json::to_vec(&fixtures[task]).unwrap()),
                    criterion: proposal::Criterion::Reference,
                    prepared_sha256: digest("prompt"),
                    answer_sha256: digest("answer"),
                    verdict: Verdict::Incorrect,
                    duration_ms: 2,
                    usage: None,
                    session: crate::live::Counts {
                        user_messages: 1,
                        assistant_messages: 1,
                        tool_calls: 0,
                        tool_results: 0,
                    },
                    stalls: 0,
                });
            }
        }
        run
    }

    #[test]
    fn pairs_reordered_rows_and_resamples_two_tasks_instead_of_four_attempts() {
        let base = sample();
        let mut other = sample();
        other.results[0].verdict = Verdict::Pass;
        other.results[0].answer_sha256 = digest("other answer");
        other.results.reverse();
        other.build_sha = Some("b".repeat(40));
        other.policy_sha256 = digest("different policy");
        let cmp = compare(&base, &other).unwrap();
        assert_eq!(cmp.tasks, 2);
        assert_eq!(cmp.candidate - cmp.baseline, 0.25);
        assert_eq!(cmp.interval, Some((0.0, 0.5)));
        assert_eq!(bootstrap(&[1.0]), None);
    }

    #[test]
    fn rejects_unpaired_and_unproven_observations() {
        let base = sample();
        assert!(serde_json::from_str::<Run>("[]").is_err());
        assert!(compare(&base, &base).is_err());
        let changes: &[fn(&mut Run)] = &[
            |r| r.mode = "offline".into(),
            |r| r.results.clear(),
            |r| r.environment.model.id = "other".into(),
            |r| r.environment.declared_model_version = None,
            |r| r.environment.omp = "19.4.6".into(),
            |r| r.environment.host_gateway = true,
            |r| r.environment.proposal_execution = true,
            |r| r.results[0].session.tool_calls = 1,
            |r| r.results[0].session.tool_results = 1,
            |r| r.results[0].session.assistant_messages = 0,
            |r| r.results[0].verdict = Verdict::Unverified,
            |r| r.results[0].verdict = Verdict::Pass,
            |r| r.results[0].answer_sha256 = digest(""),
            |r| r.results[0].criterion = proposal::Criterion::Location,
            |r| r.build_sha = None,
            |r| r.template_sha256 = digest("inconsistent template"),
            |r| {
                for row in &mut r.results {
                    row.prepared_sha256 = digest("inconsistent assembly");
                }
            },
            |r| r.verifier_sha256 = digest("new verifier"),
            |r| r.results[0].repetition = 2,
            |r| r.results[1].task_id = "debug-other".into(),
            |r| r.results[1].task_sha256 = digest("other"),
            |r| r.results[2].prepared_sha256 = digest("other"),
            |r| r.repeat = 1,
            |r| r.task_count = 3,
        ];
        for change in changes {
            let mut other = sample();
            change(&mut other);
            assert!(compare(&base, &other).is_err());
        }
    }
}
