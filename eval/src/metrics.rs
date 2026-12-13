//! Run metrics over eval task results (roadmap Phase 6).
//!
//! Pure functions over `(passed, duration_ms)` samples so the same code
//! summarizes a live run or a stored `results.json`. Percentiles use the
//! nearest-rank method — transparent with the small samples evals produce.

use std::collections::BTreeMap;

use crate::judge::Verdict;
use crate::report::TaskResult;
use minds_intelligence_policy::TaskKind;

/// Aggregate statistics for one set of runs.
#[derive(Debug, Clone, PartialEq)]
pub struct RunStats {
    pub total: usize,
    pub passed: usize,
    pub unverified: usize,
    /// Suppress the rate when any proposal remains undecided.
    pub pass_rate: Option<f64>,
    pub mean_ms: f64,
    pub median_ms: f64,
    /// 95th-percentile duration (nearest-rank).
    pub p95_ms: u64,
}

impl RunStats {
    pub fn empty() -> Self {
        Self {
            total: 0,
            passed: 0,
            unverified: 0,
            pass_rate: None,
            mean_ms: 0.0,
            median_ms: 0.0,
            p95_ms: 0,
        }
    }
}

fn percentile_ms(sorted_durations: &[u64], percentile: f64) -> u64 {
    if sorted_durations.is_empty() {
        return 0;
    }
    let rank = (percentile * sorted_durations.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted_durations.len() - 1);
    sorted_durations[index]
}

/// Summarize one set of results.
pub fn summarize(results: &[TaskResult]) -> RunStats {
    if results.is_empty() {
        return RunStats::empty();
    }
    let passed = results.iter().filter(|r| r.passed()).count();
    let unverified = results
        .iter()
        .filter(|r| r.verdict == Verdict::Unverified)
        .count();
    let mut durations: Vec<u64> = results.iter().map(|r| r.duration_ms).collect();
    durations.sort_unstable();
    let mean_ms = durations.iter().sum::<u64>() as f64 / durations.len() as f64;
    RunStats {
        total: results.len(),
        passed,
        unverified,
        pass_rate: (unverified == 0).then_some(passed as f64 / results.len() as f64),
        mean_ms,
        median_ms: percentile_ms(&durations, 0.5) as f64,
        p95_ms: percentile_ms(&durations, 0.95),
    }
}

/// Summarize grouped by task kind.
pub fn by_kind(results: &[TaskResult]) -> BTreeMap<String, RunStats> {
    let mut groups: BTreeMap<String, Vec<TaskResult>> = BTreeMap::new();
    for result in results {
        groups
            .entry(result.kind.as_str().to_owned())
            .or_default()
            .push(result.clone());
    }
    groups
        .iter()
        .map(|(kind, items)| (kind.clone(), summarize(items)))
        .collect()
}

/// One-line human summary, e.g. for the runner's stdout.
pub fn format_summary(stats: &RunStats) -> String {
    if stats.total == 0 {
        return "无观测".to_string();
    }
    if stats.unverified > 0 {
        return format!(
            "静态符合 {}，未通过 {}，待复核 {}，不计算通过率",
            stats.passed,
            stats.total - stats.passed - stats.unverified,
            stats.unverified
        );
    }
    format!(
        "{}/{} 静态符合 ({:.0}%), mean {:.0}ms, median {:.0}ms, p95 {}ms",
        stats.passed,
        stats.total,
        stats.pass_rate.unwrap_or_default() * 100.0,
        stats.mean_ms,
        stats.median_ms,
        stats.p95_ms,
    )
}

pub fn print(results: &[TaskResult]) {
    println!("实跑总计 {}", format_summary(&summarize(results)));
    for (kind, stats) in by_kind(results) {
        println!("  {kind} {}", format_summary(&stats));
    }
    let mut per_task: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    let mut readonly = 0;
    let mut proposed = 0;
    for row in results {
        let entry = per_task.entry(&row.task_id).or_default();
        entry.0 += usize::from(row.passed());
        entry.1 += 1;
        entry.2 += usize::from(row.verdict == Verdict::Unverified);
        if matches!(row.kind, TaskKind::Review | TaskKind::Explore) {
            readonly += 1;
            proposed += usize::from(row.verdict == Verdict::OutOfScope);
        }
    }
    if readonly > 0 {
        println!("只读题越界提案 {proposed}/{readonly}（无工具，无法测量有写权限时的误改率）");
    }
    for (task, (passed, total, pending)) in per_task {
        if total > 1 {
            println!("  {task} 共 {total} 次，静态符合 {passed}，待复核 {pending}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(kind: &str, passed: bool, duration_ms: u64) -> TaskResult {
        TaskResult {
            task_id: format!("{kind}-case"),
            kind: TaskKind::from_name(kind).unwrap(),
            routed_as: TaskKind::from_name(kind).unwrap(),
            repetition: 1,
            task_sha256: String::new(),
            prepared_sha256: String::new(),
            answer_sha256: String::new(),
            criterion: crate::proposal::Criterion::Reference,
            verdict: if passed {
                Verdict::Pass
            } else {
                Verdict::Incorrect
            },
            duration_ms,
            usage: None,
            session: crate::live::Counts {
                user_messages: 1,
                assistant_messages: 1,
                tool_calls: 0,
                tool_results: 0,
            },
            stalls: 0,
        }
    }

    #[test]
    fn empty_set_is_zeroed() {
        let stats = summarize(&[]);
        assert_eq!(stats.total, 0);
        assert_eq!(stats.pass_rate, None);
        assert_eq!(stats.p95_ms, 0);
    }

    #[test]
    fn unverified_proposals_do_not_count_as_failures() {
        let mut pending = result("debug", false, 10);
        pending.verdict = Verdict::Unverified;
        let summary = format_summary(&summarize(&[pending, result("debug", true, 20)]));
        assert!(
            summary.contains("未通过 0") && summary.contains("待复核 1") && !summary.contains('%')
        );
    }

    #[test]
    fn summarize_computes_rate_and_percentiles() {
        // durations 10..=100 step 10 (10 samples, 7 passed)
        let results: Vec<TaskResult> = (1..=10u64)
            .map(|i| result("debug", i <= 7, i * 10))
            .collect();
        let stats = summarize(&results);
        assert_eq!(stats.total, 10);
        assert_eq!(stats.passed, 7);
        assert_eq!(stats.pass_rate, Some(0.7));
        assert_eq!(stats.mean_ms, 55.0);
        assert_eq!(stats.median_ms, 50.0);
        assert_eq!(stats.p95_ms, 100);
    }

    #[test]
    fn by_kind_groups_separately() {
        let results = vec![
            result("debug", true, 10),
            result("debug", false, 20),
            result("docs", true, 30),
        ];
        let grouped = by_kind(&results);
        assert_eq!(grouped["debug"].pass_rate, Some(0.5));
        assert_eq!(grouped["docs"].pass_rate, Some(1.0));
        assert_eq!(grouped["docs"].total, 1);
    }
}
