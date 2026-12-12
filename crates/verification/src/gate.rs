//! Evidence gate: judge completion claims against real evidence (ADR-0020).
//!
//! A claim is only satisfied by evidence with a structured source — an exit
//! code, a structured test report, or a git diff. Model prose is never
//! evidence. Unrecognised evidence degrades to `Missing`, not `Contradicted`,
//! so a gate misjudgement costs trust less than a false accusation.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::checks::CheckResult;

/// A claim a task contract asks to have evidenced before reporting done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClaimKind {
    TestsPass,
    BuildOk,
    LintClean,
    FileChanged,
    NoUnrelatedChange,
    BehaviorReproduced,
}

impl ClaimKind {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "TestsPass" | "tests-pass" => Self::TestsPass,
            "BuildOk" | "build-ok" => Self::BuildOk,
            "LintClean" | "lint-clean" => Self::LintClean,
            "FileChanged" | "file-changed" => Self::FileChanged,
            "NoUnrelatedChange" | "no-unrelated-change" => Self::NoUnrelatedChange,
            "BehaviorReproduced" | "behavior-reproduced" => Self::BehaviorReproduced,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TestsPass => "tests-pass",
            Self::BuildOk => "build-ok",
            Self::LintClean => "lint-clean",
            Self::FileChanged => "file-changed",
            Self::NoUnrelatedChange => "no-unrelated-change",
            Self::BehaviorReproduced => "behavior-reproduced",
        }
    }
}

/// Where a piece of evidence came from. Only these structured sources count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "kebab-case")]
pub enum EvidenceSource {
    ExitCode { command: String, code: i32 },
    TestReport { passed: u32, failed: u32 },
    GitDiff { files: Vec<PathBuf> },
    TraceSpan { span_id: String },
}

/// One structured piece of evidence, with when it was observed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub claim: ClaimKind,
    pub source: EvidenceSource,
    /// Unix seconds when the evidence was produced.
    pub at_unix: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

impl Evidence {
    pub fn from_check(claim: ClaimKind, result: &CheckResult, at_unix: i64) -> Self {
        let code = result.exit_code.unwrap_or(-1);
        Self {
            claim,
            source: EvidenceSource::ExitCode {
                command: result.id.clone(),
                code,
            },
            at_unix,
            detail: format!("{}ms", result.duration_ms),
        }
    }

    /// Does this evidence positively prove the claim?
    pub fn proves(&self) -> bool {
        match &self.source {
            EvidenceSource::ExitCode { code, .. } => *code == 0,
            EvidenceSource::TestReport { passed, failed } => *failed == 0 && *passed > 0,
            EvidenceSource::GitDiff { files } => !files.is_empty(),
            EvidenceSource::TraceSpan { .. } => false,
        }
    }

    /// Does this evidence positively disprove the claim?
    pub fn contradicts(&self) -> bool {
        match &self.source {
            EvidenceSource::ExitCode { code, .. } => *code != 0 && *code != -1,
            EvidenceSource::TestReport { failed, .. } => *failed > 0,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateStatus {
    Satisfied,
    Missing,
    Contradicted,
    Stale,
}

/// Evidence the gate could discharge a claim with (target files for diffs).
#[derive(Debug, Clone, Default)]
pub struct GateContext {
    pub claimed_at_unix: i64,
    pub target_files: Vec<PathBuf>,
}

/// The spec extracted from a task contract: which claims, plus context.
#[derive(Debug, Clone)]
pub struct ContractSpec {
    pub claims: Vec<ClaimKind>,
    pub context: GateContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimVerdict {
    pub claim: ClaimKind,
    pub status: GateStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detail: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateReport {
    pub overall: GateStatus,
    pub verdicts: Vec<ClaimVerdict>,
    /// Missing claims, for the nudge/block flows.
    #[serde(default)]
    pub missing: Vec<ClaimKind>,
}

/// Judge claims against collected evidence. Evidence produced after the
/// claim was made does not count (`Stale` when it is the only evidence).
pub fn judge(spec: &ContractSpec, evidence: &[Evidence]) -> GateReport {
    let mut verdicts = Vec::with_capacity(spec.claims.len());
    let mut missing = Vec::new();
    let mut overall = GateStatus::Satisfied;
    for claim in &spec.claims {
        let relevant: Vec<&Evidence> = evidence.iter().filter(|e| e.claim == *claim).collect();
        let fresh: Vec<&&Evidence> = relevant
            .iter()
            .filter(|e| e.at_unix <= spec.context.claimed_at_unix)
            .collect();
        // Failure evidence wins over success evidence for the same claim:
        // one failing run is not cancelled by another passing one when both
        // are fresh — the claim must be re-established after the failure.
        let verdict = if fresh.iter().any(|e| e.contradicts()) {
            ClaimVerdict {
                claim: *claim,
                status: GateStatus::Contradicted,
                detail: vec!["已有失败证据：退出码非 0 或测试失败".into()],
            }
        } else if fresh.iter().any(|e| e.proves()) {
            claim_diff_ok(*claim, &spec.context, &fresh)
        } else if relevant.iter().any(|e| e.proves() || e.contradicts()) {
            ClaimVerdict {
                claim: *claim,
                status: GateStatus::Stale,
                detail: vec!["证据的产生时间晚于完成声明".into()],
            }
        } else {
            ClaimVerdict {
                claim: *claim,
                status: GateStatus::Missing,
                detail: vec!["缺少可核验的证据（仅模型自述不算）".into()],
            }
        };
        if verdict.status != GateStatus::Satisfied {
            missing.push(*claim);
            overall = worse(overall, verdict.status);
        }
        verdicts.push(verdict);
    }
    GateReport {
        overall,
        verdicts,
        missing,
    }
}

/// Diff-based claims need the diff to actually touch the target files.
fn claim_diff_ok(claim: ClaimKind, ctx: &GateContext, fresh: &[&&Evidence]) -> ClaimVerdict {
    let touched: Vec<&PathBuf> = fresh
        .iter()
        .filter_map(|e| match &e.source {
            EvidenceSource::GitDiff { files } => Some(files),
            _ => None,
        })
        .flatten()
        .collect();
    match claim {
        ClaimKind::FileChanged if !ctx.target_files.is_empty() && !touched.is_empty() => {
            let hit = ctx.target_files.iter().any(|t| touched.contains(&t));
            ClaimVerdict {
                claim,
                status: if hit {
                    GateStatus::Satisfied
                } else {
                    GateStatus::Contradicted
                },
                detail: if hit {
                    Vec::new()
                } else {
                    vec!["git diff 未包含目标文件".into()]
                },
            }
        }
        ClaimKind::NoUnrelatedChange if !ctx.target_files.is_empty() && !touched.is_empty() => {
            let ok = touched.iter().all(|f| ctx.target_files.contains(f));
            ClaimVerdict {
                claim,
                status: if ok {
                    GateStatus::Satisfied
                } else {
                    GateStatus::Contradicted
                },
                detail: if ok {
                    Vec::new()
                } else {
                    vec!["git diff 包含契约外文件".into()]
                },
            }
        }
        // Diff claims reach here only when there is no usable diff evidence
        // (no target files, or no GitDiff): that is Missing, not proof — a
        // zero exit code alone cannot show the right files changed.
        ClaimKind::FileChanged | ClaimKind::NoUnrelatedChange => ClaimVerdict {
            claim,
            status: GateStatus::Missing,
            detail: vec!["缺少 git diff 证据".into()],
        },
        _ => ClaimVerdict {
            claim,
            status: GateStatus::Satisfied,
            detail: Vec::new(),
        },
    }
}

fn rank(status: GateStatus) -> u8 {
    match status {
        GateStatus::Satisfied => 0,
        GateStatus::Missing => 1,
        GateStatus::Stale => 2,
        GateStatus::Contradicted => 3,
    }
}

fn worse(a: GateStatus, b: GateStatus) -> GateStatus {
    if rank(b) > rank(a) { b } else { a }
}

/// Collect git-diff evidence for the workspace (changed file paths).
pub fn git_diff_evidence(root: &Path, claim: ClaimKind, at_unix: i64) -> Evidence {
    let files = minds_git::status(root).map_or_else(
        |_| Vec::new(),
        |state| {
            state
                .changes
                .iter()
                .filter(|c| !c.outside_workspace)
                .map(|c| PathBuf::from(&c.path))
                .collect()
        },
    );
    Evidence {
        claim,
        source: EvidenceSource::GitDiff { files },
        at_unix,
        detail: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(claims: Vec<ClaimKind>) -> ContractSpec {
        ContractSpec {
            claims,
            context: GateContext {
                claimed_at_unix: 1_000,
                target_files: vec![PathBuf::from("src/a.rs")],
            },
        }
    }

    fn exit(claim: ClaimKind, code: i32, at: i64) -> Evidence {
        Evidence {
            claim,
            source: EvidenceSource::ExitCode {
                command: "cargo test".into(),
                code,
            },
            at_unix: at,
            detail: String::new(),
        }
    }

    #[test]
    fn exit_code_zero_satisfies() {
        let report = judge(
            &spec(vec![ClaimKind::TestsPass]),
            &[exit(ClaimKind::TestsPass, 0, 900)],
        );
        assert_eq!(report.overall, GateStatus::Satisfied);
    }

    #[test]
    fn failing_exit_code_contradicts() {
        let report = judge(
            &spec(vec![ClaimKind::TestsPass]),
            &[exit(ClaimKind::TestsPass, 101, 900)],
        );
        assert_eq!(report.overall, GateStatus::Contradicted);
    }

    #[test]
    fn no_evidence_is_missing_not_satisfied() {
        let report = judge(&spec(vec![ClaimKind::BuildOk]), &[]);
        assert_eq!(report.overall, GateStatus::Missing);
        assert_eq!(report.missing, vec![ClaimKind::BuildOk]);
    }

    #[test]
    fn evidence_after_claim_is_stale() {
        let report = judge(
            &spec(vec![ClaimKind::TestsPass]),
            &[exit(ClaimKind::TestsPass, 0, 2_000)],
        );
        assert_eq!(report.overall, GateStatus::Stale);
    }

    #[test]
    fn model_prose_is_not_evidence() {
        let report = judge(
            &spec(vec![ClaimKind::TestsPass]),
            &[Evidence {
                claim: ClaimKind::TestsPass,
                source: EvidenceSource::TraceSpan {
                    span_id: "s1".into(),
                },
                at_unix: 900,
                detail: "测试已通过".into(),
            }],
        );
        assert_eq!(report.overall, GateStatus::Missing);
    }

    #[test]
    fn diff_must_touch_target_files() {
        let ev = Evidence {
            claim: ClaimKind::FileChanged,
            source: EvidenceSource::GitDiff {
                files: vec![PathBuf::from("src/other.rs")],
            },
            at_unix: 900,
            detail: String::new(),
        };
        let report = judge(&spec(vec![ClaimKind::FileChanged]), &[ev]);
        assert_eq!(report.overall, GateStatus::Contradicted);
    }

    #[test]
    fn claim_names_roundtrip() {
        for kind in [
            ClaimKind::TestsPass,
            ClaimKind::BuildOk,
            ClaimKind::LintClean,
            ClaimKind::FileChanged,
            ClaimKind::NoUnrelatedChange,
            ClaimKind::BehaviorReproduced,
        ] {
            assert_eq!(ClaimKind::from_name(kind.as_str()), Some(kind));
        }
    }
}
