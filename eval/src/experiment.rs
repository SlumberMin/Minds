//! A/B experiment comparison (roadmap Phase 6).
//!
//! Compares two arms' pass rates with a two-proportion z-test and reports
//! Wilson score intervals. The point of the interval matters more than the
//! point estimate: an eval with 30 tasks cannot distinguish 70% from 80%,
//! and a report that only shows the average would pretend otherwise.
//!
//! Significance is declared at p < 0.05 (two-sided). Samples below ~30 per
//! arm are flagged as underpowered in the verdict even when p is small.

/// One arm's statistics.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmStats {
    pub n: usize,
    pub passed: usize,
    pub rate: f64,
    /// Wilson score interval at 95% confidence.
    pub wilson_low: f64,
    pub wilson_high: f64,
}

impl ArmStats {
    pub fn from_outcomes(outcomes: &[bool]) -> Self {
        let n = outcomes.len();
        let passed = outcomes.iter().filter(|passed| **passed).count();
        let rate = if n == 0 {
            0.0
        } else {
            passed as f64 / n as f64
        };
        let (low, high) = wilson_interval(passed, n);
        Self {
            n,
            passed,
            rate,
            wilson_low: low,
            wilson_high: high,
        }
    }
}

/// Wilson score interval (95%, z = 1.96) for `passed` of `n`.
/// Returns `(0, 1)` for an empty sample — total uncertainty, honestly.
pub fn wilson_interval(passed: usize, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let z = 1.96_f64;
    let nf = n as f64;
    let phat = passed as f64 / nf;
    let denom = 1.0 + z * z / nf;
    let centre = phat + z * z / (2.0 * nf);
    let margin = z * ((phat * (1.0 - phat) / nf) + z * z / (4.0 * nf * nf)).sqrt();
    (
        ((centre - margin) / denom).clamp(0.0, 1.0),
        ((centre + margin) / denom).clamp(0.0, 1.0),
    )
}

/// Standard normal CDF via the error function (Abramowitz–Stegun 7.1.26,
/// |epsilon| <= 1.5e-7 — plenty for a significance readout).
fn norm_cdf(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

fn erf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-x * x).exp();
    sign * y
}

/// Two-proportion z-test: returns `(z, two-sided p)`.
pub fn two_proportion_ztest(
    passed_a: usize,
    n_a: usize,
    passed_b: usize,
    n_b: usize,
) -> (f64, f64) {
    if n_a == 0 || n_b == 0 {
        return (0.0, 1.0);
    }
    let p_a = passed_a as f64 / n_a as f64;
    let p_b = passed_b as f64 / n_b as f64;
    let pooled = (passed_a + passed_b) as f64 / (n_a + n_b) as f64;
    let se = (pooled * (1.0 - pooled) * (1.0 / n_a as f64 + 1.0 / n_b as f64)).sqrt();
    if se == 0.0 {
        return (0.0, 1.0);
    }
    let z = (p_a - p_b) / se;
    let p = 2.0 * (1.0 - norm_cdf(z.abs()));
    (z, p.clamp(0.0, 1.0))
}

/// Full comparison report for two arms.
#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentReport {
    pub baseline: ArmStats,
    pub candidate: ArmStats,
    /// candidate rate − baseline rate.
    pub delta: f64,
    pub z: f64,
    pub p_value: f64,
    pub significant: bool,
    pub verdict: String,
}

/// Compare candidate against baseline outcomes.
pub fn compare(baseline: &[bool], candidate: &[bool]) -> ExperimentReport {
    let base = ArmStats::from_outcomes(baseline);
    let cand = ArmStats::from_outcomes(candidate);
    let (z, p_value) = two_proportion_ztest(base.passed, base.n, cand.passed, cand.n);
    let delta = cand.rate - base.rate;
    let significant = p_value < 0.05;
    let underpowered = base.n < 30 || cand.n < 30;

    let verdict = if base.n == 0 || cand.n == 0 {
        "样本为空，无法比较".to_owned()
    } else if significant && delta > 0.0 {
        let suffix = if underpowered {
            "（样本小于 30/臂，结论仅供参考）"
        } else {
            ""
        };
        format!("候选显著优于基线（p={p_value:.3}）{suffix}")
    } else if significant && delta < 0.0 {
        let suffix = if underpowered {
            "（样本小于 30/臂，结论仅供参考）"
        } else {
            ""
        };
        format!("候选显著差于基线（p={p_value:.3}）{suffix}")
    } else if underpowered {
        format!(
            "差异不显著（p={p_value:.3}）；样本不足（基线 {}、候选 {}），建议各至少 30 再判",
            base.n, cand.n
        )
    } else {
        format!("差异不显著（p={p_value:.3}）")
    };

    ExperimentReport {
        baseline: base,
        candidate: cand,
        delta,
        z,
        p_value,
        significant,
        verdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm(n: usize, passed: usize) -> Vec<bool> {
        (0..n).map(|i| i < passed).collect()
    }

    #[test]
    fn wilson_interval_known_values() {
        // 50/100 at 95%: approximately (0.404, 0.596).
        let (low, high) = wilson_interval(50, 100);
        assert!((low - 0.4038).abs() < 0.005, "low={low}");
        assert!((high - 0.5962).abs() < 0.005, "high={high}");
        assert_eq!(wilson_interval(0, 0), (0.0, 1.0));
    }

    #[test]
    fn large_gap_is_significant() {
        let report = compare(&arm(100, 50), &arm(100, 75));
        assert!(report.significant, "p={}", report.p_value);
        assert!(report.delta > 0.2);
        assert!(report.verdict.contains("显著优于"));
    }

    #[test]
    fn small_gap_is_not_significant() {
        let report = compare(&arm(100, 50), &arm(100, 55));
        assert!(!report.significant, "p={}", report.p_value);
        assert!(report.verdict.contains("不显著"));
    }

    #[test]
    fn tiny_samples_are_flagged_underpowered() {
        let report = compare(&arm(10, 5), &arm(10, 9));
        assert_eq!(report.baseline.n, 10);
        assert!(
            report.verdict.contains("样本不足") || report.verdict.contains("仅供参考"),
            "{}",
            report.verdict
        );
    }

    #[test]
    fn identical_arms_have_zero_delta() {
        let report = compare(&arm(40, 20), &arm(40, 20));
        assert_eq!(report.delta, 0.0);
        assert!(!report.significant);
    }

    #[test]
    fn empty_arm_cannot_compare() {
        let report = compare(&[], &arm(10, 5));
        assert!(report.verdict.contains("样本为空"));
        assert_eq!(report.p_value, 1.0);
    }
}
