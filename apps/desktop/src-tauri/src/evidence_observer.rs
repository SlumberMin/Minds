//! Evidence observer — the evidence gate's sidecar next to the trace
//! observer (ADR-0020). On each `TurnYielded` it judges the turn's
//! acceptance claims against structured evidence collected that turn:
//! check presets that already ran (reused, never re-executed) and the
//! workspace git diff. It appends a `Notice` to the batch; it never blocks
//! the sink and never modifies delivered events.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use minds_runtime::domain::{Notice, NoticeLevel, RuntimeEvent, ToolCallPhase, TurnStatus};
use minds_verification::gate::{self, ClaimKind, ContractSpec, Evidence, GateContext};

use crate::commands::checks::CheckResult;

/// Per-session evidence observer. Cloneable (wraps `Arc<Mutex<…>>`).
#[derive(Clone)]
pub struct EvidenceObserver {
    inner: Arc<Mutex<EvidenceInner>>,
}

struct EvidenceInner {
    /// Acceptance claims for the current task (kind name -> evidence ids).
    claims: Vec<ClaimKind>,
    /// Evidence collected during the current turn, by claim kind.
    evidence: HashMap<String, Vec<Evidence>>,
    /// Check runs this turn, keyed by preset id, for reuse.
    check_results: HashMap<String, CheckResult>,
    workspace_root: Option<PathBuf>,
}

impl EvidenceObserver {
    pub fn new(workspace_root: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(EvidenceInner {
                claims: Vec::new(),
                evidence: HashMap::new(),
                check_results: HashMap::new(),
                workspace_root,
            })),
        }
    }

    /// Set the acceptance claims for the next turn (from the task contract).
    pub fn set_claims(&self, claims: Vec<String>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.claims = claims
                .iter()
                .filter_map(|c| ClaimKind::from_name(c))
                .collect();
            inner.evidence.clear();
            inner.check_results.clear();
        }
    }

    /// Observe one event; returns an advisory Notice when a turn yields.
    pub fn observe(&self, event: &RuntimeEvent) -> Option<Notice> {
        let mut inner = self.inner.lock().ok()?;
        match event {
            RuntimeEvent::ToolCall { event: tool_event } => {
                if tool_event.phase == ToolCallPhase::Finished
                    && let Some(exit) = tool_event.exit_code
                {
                    let claim = claim_for_tool(&tool_event.tool);
                    let ev = Evidence {
                        claim,
                        source: minds_verification::gate::EvidenceSource::ExitCode {
                            command: tool_event.tool.clone(),
                            code: exit,
                        },
                        at_unix: now_unix(),
                        detail: String::new(),
                    };
                    inner
                        .evidence
                        .entry(claim.as_str().into())
                        .or_default()
                        .push(ev);
                }
                None
            }
            RuntimeEvent::TurnYielded { status, .. } => {
                if *status != TurnStatus::Completed || inner.claims.is_empty() {
                    return None;
                }
                let now = now_unix();
                // Snapshot and clear under the lock, then release it BEFORE
                // running git subprocesses below: the pump thread must not
                // stall behind a slow diff.
                let claims_snapshot = inner.claims.clone();
                let workspace_snapshot = inner.workspace_root.clone();
                let mut all: Vec<Evidence> = std::mem::take(&mut inner.evidence)
                    .into_values()
                    .flatten()
                    .collect();
                let results_snapshot: Vec<_> = inner.check_results.clone().into_iter().collect();
                inner.check_results.clear();
                drop(inner);
                // Reuse check results already produced this turn (zero extra execution).
                for (id, result) in &results_snapshot {
                    if let Some(claim) = claim_for_check_id(id) {
                        all.push(Evidence::from_check(claim, result, now));
                    }
                }
                if let Some(root) = &workspace_snapshot {
                    all.push(gate::git_diff_evidence(root, ClaimKind::FileChanged, now));
                    all.push(gate::git_diff_evidence(
                        root,
                        ClaimKind::NoUnrelatedChange,
                        now,
                    ));
                }
                let touched = all
                    .iter()
                    .filter_map(|e| match &e.source {
                        minds_verification::gate::EvidenceSource::GitDiff { files } => {
                            Some(files.clone())
                        }
                        _ => None,
                    })
                    .flatten()
                    .collect::<Vec<_>>();
                let spec = ContractSpec {
                    claims: claims_snapshot,
                    context: GateContext {
                        claimed_at_unix: now,
                        target_files: touched,
                    },
                };
                let report = gate::judge(&spec, &all);
                Some(Notice {
                    level: if report.overall == minds_verification::gate::GateStatus::Satisfied {
                        NoticeLevel::Info
                    } else {
                        NoticeLevel::Warning
                    },
                    message: format!(
                        "[evidence:{}] {}",
                        status_label(report.overall),
                        summarize(&report)
                    ),
                    code: Some("evidence-gate".into()),
                })
            }
            _ => None,
        }
    }

    /// Record a check run (called by the check command path).
    #[allow(dead_code)]
    pub fn record_check(&self, result: CheckResult) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.check_results.insert(result.id.clone(), result);
        }
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn claim_for_tool(tool: &str) -> ClaimKind {
    let t = tool.to_lowercase();
    if t.contains("test") || t.contains("check") {
        ClaimKind::TestsPass
    } else if t.contains("lint") {
        ClaimKind::LintClean
    } else if t.contains("build") || t.contains("compile") {
        ClaimKind::BuildOk
    } else {
        ClaimKind::TestsPass
    }
}

fn claim_for_check_id(id: &str) -> Option<ClaimKind> {
    match id {
        "script:test" | "cargo:test" => Some(ClaimKind::TestsPass),
        "script:lint" => Some(ClaimKind::LintClean),
        "script:check" => Some(ClaimKind::BuildOk),
        _ => None,
    }
}

fn status_label(status: minds_verification::gate::GateStatus) -> &'static str {
    match status {
        minds_verification::gate::GateStatus::Satisfied => "satisfied",
        minds_verification::gate::GateStatus::Missing => "missing",
        minds_verification::gate::GateStatus::Contradicted => "contradicted",
        minds_verification::gate::GateStatus::Stale => "stale",
    }
}

fn summarize(report: &minds_verification::gate::GateReport) -> String {
    if report.missing.is_empty() {
        return "本回合声明均有结构化证据。".into();
    }
    let names: Vec<&str> = report.missing.iter().map(|c| c.as_str()).collect();
    format!("缺少证据的声明：{}", names.join("、"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_turn_without_evidence_reports_missing() {
        let observer = EvidenceObserver::new(None);
        observer.set_claims(vec!["TestsPass".into()]);
        let notice = observer
            .observe(&RuntimeEvent::TurnYielded {
                turn_id: "t1".into(),
                status: TurnStatus::Completed,
                usage: None,
            })
            .expect("notice");
        assert!(notice.message.contains("missing"), "{}", notice.message);
    }

    #[test]
    fn zero_exit_code_satisfies() {
        let observer = EvidenceObserver::new(None);
        observer.set_claims(vec!["TestsPass".into()]);
        let ev = RuntimeEvent::ToolCall {
            event: minds_runtime::domain::ToolCallEvent {
                call_id: "c1".into(),
                tool: "cargo test".into(),
                phase: ToolCallPhase::Finished,
                input: None,
                output: None,
                exit_code: Some(0),
                error: None,
            },
        };
        let _ = observer.observe(&ev);
        let notice = observer
            .observe(&RuntimeEvent::TurnYielded {
                turn_id: "t1".into(),
                status: TurnStatus::Completed,
                usage: None,
            })
            .expect("notice");
        assert!(notice.message.contains("satisfied"), "{}", notice.message);
    }
}
