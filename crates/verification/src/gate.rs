//! Evidence gate: judge completion claims against real evidence (ADR-0020).
//!
//! A claim is only satisfied by evidence with a structured source — an exit
//! code, a structured test report, or a git diff. Model prose is never
//! evidence. Unrecognised evidence degrades to `Missing`, not `Contradicted`,
//! so a gate misjudgement costs trust less than a false accusation.

use std::path::PathBuf;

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

    /// Exact project preset identities. A generic check or review does not
    /// establish that a build, test suite or reproducer actually ran.
    pub fn for_check(id: &str) -> Option<Self> {
        match id {
            "cargo:test" | "script:test" | "cargo test" => Some(Self::TestsPass),
            "script:lint" => Some(Self::LintClean),
            "script:build" | "cargo:build" | "cargo build" => Some(Self::BuildOk),
            _ => None,
        }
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
    ExitCode {
        command: String,
        code: i32,
    },
    Reproduction {
        command: String,
        before: i32,
        after: i32,
    },
    TestReport {
        passed: u32,
        failed: u32,
    },
    GitDiff {
        files: Vec<PathBuf>,
    },
    TraceSpan {
        span_id: String,
    },
    Unavailable,
    StaleCheck,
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
        let source = match result.exit_code {
            Some(code)
                if ClaimKind::for_check(&result.id) == Some(claim)
                    && result.status == if code == 0 { "passed" } else { "failed" } =>
            {
                EvidenceSource::ExitCode {
                    command: result.id.clone(),
                    code,
                }
            }
            _ => EvidenceSource::Unavailable,
        };
        Self {
            claim,
            source,
            at_unix,
            detail: format!("{}ms", result.duration_ms),
        }
    }

    pub fn proves(&self) -> bool {
        match &self.source {
            EvidenceSource::ExitCode { command, code: 0 } => {
                ClaimKind::for_check(command) == Some(self.claim)
            }
            EvidenceSource::TestReport { passed, failed: 0 } => {
                self.claim == ClaimKind::TestsPass && *passed > 0
            }
            EvidenceSource::Reproduction {
                command,
                before,
                after: 0,
            } => {
                self.claim == ClaimKind::BehaviorReproduced
                    && ClaimKind::for_check(command) == Some(ClaimKind::TestsPass)
                    && *before != 0
            }
            EvidenceSource::GitDiff { files } => {
                self.claim == ClaimKind::FileChanged && !files.is_empty()
            }
            _ => false,
        }
    }

    pub fn contradicts(&self) -> bool {
        match &self.source {
            EvidenceSource::ExitCode { command, code } => {
                ClaimKind::for_check(command) == Some(self.claim) && *code != 0
            }
            EvidenceSource::TestReport { failed, .. } => {
                self.claim == ClaimKind::TestsPass && *failed > 0
            }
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

/// Judge the latest attempt for each preset, in observation order. A retry
/// supersedes the same check, never a different failing suite. Only deltas
/// since turn start may be supplied as GitDiff.
pub fn judge(spec: &ContractSpec, evidence: &[Evidence]) -> GateReport {
    let mut report = GateReport {
        overall: if spec.claims.is_empty() {
            GateStatus::Missing
        } else {
            GateStatus::Satisfied
        },
        verdicts: Vec::with_capacity(spec.claims.len()),
        missing: Vec::new(),
    };
    for &claim in &spec.claims {
        let (status, detail) = verdict(claim, &spec.context, evidence);
        if status != GateStatus::Satisfied {
            report.missing.push(claim);
            report.overall = worse(report.overall, status);
        }
        report.verdicts.push(ClaimVerdict {
            claim,
            status,
            detail: detail.map(String::from).into_iter().collect(),
        });
    }
    report
}

fn verdict(
    claim: ClaimKind,
    ctx: &GateContext,
    evidence: &[Evidence],
) -> (GateStatus, Option<&'static str>) {
    use GateStatus::*;
    let missing = (Missing, Some("未取得可核验的证据"));
    if claim == ClaimKind::NoUnrelatedChange && ctx.target_files.is_empty() {
        return (Missing, Some("任务未指定允许改动的文件"));
    }
    let ok = (Satisfied, None);
    let mut seen = std::collections::HashSet::new();
    let mut proven = false;
    let mut stale = false;
    let mut unavailable = false;
    let mut entries: Vec<_> = evidence.iter().filter(|e| e.claim == claim).collect();
    entries.sort_by_key(|e| e.at_unix);
    for entry in entries.into_iter().rev() {
        if entry.at_unix > ctx.claimed_at_unix {
            stale |= entry.proves()
                || entry.contradicts()
                || matches!(entry.source, EvidenceSource::GitDiff { .. });
            continue;
        }
        match &entry.source {
            EvidenceSource::GitDiff { files } if claim == ClaimKind::FileChanged => {
                if files.is_empty() {
                    return missing;
                }
                return if ctx.target_files.is_empty()
                    || files.iter().any(|f| ctx.target_files.contains(f))
                {
                    ok
                } else {
                    (Contradicted, Some("本轮改动未包含目标文件"))
                };
            }
            EvidenceSource::GitDiff { files } if claim == ClaimKind::NoUnrelatedChange => {
                return if files.iter().all(|f| ctx.target_files.contains(f)) {
                    ok
                } else {
                    (Contradicted, Some("本轮改动包含契约外文件"))
                };
            }
            EvidenceSource::ExitCode { command, .. } if !seen.insert(command) => continue,
            EvidenceSource::StaleCheck => stale = true,
            EvidenceSource::Unavailable => unavailable = true,
            _ => {}
        }
        if entry.contradicts() {
            return (Contradicted, Some("检查失败"));
        }
        proven |= entry.proves();
    }
    if stale {
        (Stale, Some("检查版本不匹配或证据晚于完成声明"))
    } else if proven && !unavailable {
        ok
    } else {
        missing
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

#[cfg(test)]
mod tests;
