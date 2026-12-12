//! Run metrics over eval task results (roadmap Phase 6).
//!
//! Pure functions over `(passed, duration_ms)` samples so the same code
//! summarizes a live run or a stored `results.json`. Percentiles use the
//! nearest-rank method — transparent with the small samples evals produce.

use std::collections::BTreeMap;

use crate::TaskResult;

/// Aggregate statistics for one set of runs.
#[derive(Debug, Clone, PartialEq)]
pub struct RunStats {
    pub total: usize,
    pub passed: usize,
    /// Pass rate in `[0, 1]`; 0 for an empty set.
    pub pass_rate: f64,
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
            pass_rate: 0.0,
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
    let passed = results.iter().filter(|r| r.passed).count();
    let mut durations: Vec<u64> = results.iter().map(|r| r.duration_ms).collect();
    durations.sort_unstable();
    let mean_ms = durations.iter().sum::<u64>() as f64 / durations.len() as f64;
    RunStats {
        total: results.len(),
        passed,
        pass_rate: passed as f64 / results.len() as f64,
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
            .entry(result.kind.clone())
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
    format!(
        "{}/{} passed ({:.0}%), mean {:.0}ms, median {:.0}ms, p95 {}ms",
        stats.passed,
        stats.total,
        stats.pass_rate * 100.0,
        stats.mean_ms,
        stats.median_ms,
        stats.p95_ms,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(kind: &str, passed: bool, duration_ms: u64) -> TaskResult {
        TaskResult {
            task_id: format!("{kind}-case"),
            kind: kind.to_owned(),
            passed,
            duration_ms,
            error: None,
        }
    }

    #[test]
    fn empty_set_is_zeroed() {
        let stats = summarize(&[]);
        assert_eq!(stats.total, 0);
        assert_eq!(stats.pass_rate, 0.0);
        assert_eq!(stats.p95_ms, 0);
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
        assert!((stats.pass_rate - 0.7).abs() < f64::EPSILON);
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
        assert_eq!(grouped["debug"].pass_rate, 0.5);
        assert_eq!(grouped["docs"].pass_rate, 1.0);
        assert_eq!(grouped["docs"].total, 1);
    }
}
