//! Per-session advisory gate (ADR-0020). Only the host's preset runner
//! issues check receipts. Tool names, shell output and model text never do.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use minds_runtime::domain::{Notice, NoticeLevel, RuntimeEvent, TurnStatus};
use minds_verification::gate::{
    self, ClaimKind, ContractSpec, Evidence, EvidenceSource, GateContext, GateStatus,
};
use minds_verification::receipts::{CheckLog, Ticket};
use minds_verification::workspace::{WorkspaceVersion, relative_file};

use crate::commands::checks::CheckResult;

#[derive(Clone)]
pub struct EvidenceObserver {
    inner: Arc<Mutex<State>>,
}

type ReportRows = Vec<(String, String, String)>;

struct State {
    epoch: u64,
    closed: HashSet<String>,
    last_report: ReportRows,
    root: Option<PathBuf>,
    pending: Option<Contract>,
    active: Option<Turn>,
}

struct Contract {
    epoch: u64,
    claims: Vec<ClaimKind>,
    targets: Vec<PathBuf>,
    valid_targets: bool,
    unknown: bool,
}

struct Turn {
    id: String,
    contract: Contract,
    baseline: Option<WorkspaceVersion>,
    checks: CheckLog,
}

pub(crate) struct CheckTicket {
    observer: EvidenceObserver,
    ticket: Ticket,
}

impl EvidenceObserver {
    pub fn new(workspace_root: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(State {
                root: workspace_root.and_then(|path| path.canonicalize().ok()),
                epoch: 0,
                closed: HashSet::new(),
                last_report: Vec::new(),
                pending: None,
                active: None,
            })),
        }
    }

    /// Ordered UI rows. No user-provided strings, paths or command output.
    pub fn last_report(&self) -> Vec<(String, String, String)> {
        self.inner
            .lock()
            .map(|s| s.last_report.clone())
            .unwrap_or_default()
    }

    pub fn set_claims(&self, claims: Vec<String>) {
        self.set_claims_with_targets(claims, Vec::new());
    }

    /// Targets must come from the task, never the observed diff.
    pub fn set_claims_with_targets(&self, claims: Vec<String>, targets: Vec<PathBuf>) {
        if let Ok(mut state) = self.inner.lock() {
            state.epoch = state.epoch.wrapping_add(1);
            state.last_report.clear();
            let parsed: Vec<_> = claims
                .iter()
                .filter_map(|s| ClaimKind::from_name(s))
                .collect();
            let valid = targets.iter().all(|path| relative_file(path));
            state.pending = Some(Contract {
                epoch: state.epoch,
                unknown: parsed.len() != claims.len() || !valid,
                claims: parsed,
                targets: if valid { targets } else { Vec::new() },
                valid_targets: valid,
            });
        }
    }

    /// None on success: this advisory never certifies completion.
    pub fn observe(&self, event: &RuntimeEvent) -> Option<Notice> {
        let mut state = self.inner.lock().ok()?;
        match event {
            RuntimeEvent::Bound { session } => {
                if let Some(cwd) = &session.cwd {
                    state.root = Path::new(cwd).canonicalize().ok();
                }
                None
            }
            RuntimeEvent::TurnStarted { turn_id } => {
                if state.closed.contains(turn_id)
                    || state
                        .active
                        .as_ref()
                        .is_some_and(|turn| turn.id == *turn_id)
                {
                    return None;
                }
                if let Some(previous) = state.active.take() {
                    state.closed.insert(previous.id);
                }
                state.last_report.clear();
                let contract = state.pending.take()?;
                let needs_diff = contract.valid_targets
                    && (contract.claims.contains(&ClaimKind::FileChanged)
                        || (!contract.targets.is_empty()
                            && contract.claims.contains(&ClaimKind::NoUnrelatedChange)));
                let root = state.root.clone();
                let epoch = contract.epoch;
                state.active = Some(Turn {
                    id: turn_id.clone(),
                    contract,
                    baseline: None,
                    checks: CheckLog::default(),
                });
                drop(state);
                if needs_diff {
                    let baseline = root.as_deref().and_then(WorkspaceVersion::capture);
                    if let Some(turn) = self.inner.lock().ok()?.active.as_mut()
                        && turn.contract.epoch == epoch
                    {
                        turn.baseline = baseline;
                    }
                }
                None
            }
            RuntimeEvent::TurnYielded {
                turn_id, status, ..
            } => {
                if state.closed.contains(turn_id)
                    || state
                        .active
                        .as_ref()
                        .is_some_and(|turn| turn.id != *turn_id)
                {
                    return None;
                }
                state.closed.insert(turn_id.clone());
                let root = state.root.clone();
                let turn = state.active.take();
                // Streams without a start cannot establish a baseline or own a check.
                let contract = if turn.is_none() {
                    state.pending.take()
                } else {
                    None
                };
                drop(state);
                if *status != TurnStatus::Completed {
                    return None;
                }
                let (contract, evidence) = match turn {
                    Some(turn) => turn.finish(root.as_deref()),
                    None => (contract?, Vec::new()),
                };
                let epoch = contract.epoch;
                let (report, notice) = contract.judge(evidence);
                let mut state = self.inner.lock().ok()?;
                if state.epoch != epoch {
                    return None;
                }
                state.last_report = report;
                notice
            }
            RuntimeEvent::Stopped { .. } => {
                state.epoch = state.epoch.wrapping_add(1);
                state.last_report.clear();
                state.closed.clear();
                state.pending = None;
                state.active = None;
                None
            }
            _ => None,
        }
    }

    pub(crate) fn active_in(&self, root: &Path) -> bool {
        let Ok(state) = self.inner.lock() else {
            return false;
        };
        let Some(expected) = state.root.as_ref().filter(|_| state.active.is_some()) else {
            return false;
        };
        expected == root || root.canonicalize().as_ref().ok() == Some(expected)
    }

    pub(crate) fn begin_check(&self, root: &Path, id: &str) -> Option<CheckTicket> {
        let root = root.canonicalize().ok()?;
        let mut state = self.inner.lock().ok()?;
        if state.root.as_ref()? != &root {
            return None;
        }
        let turn = state.active.as_mut()?;
        let ticket = turn.checks.begin(id, &turn.contract.claims, now())?;
        Some(CheckTicket {
            observer: self.clone(),
            ticket,
        })
    }
}

impl CheckTicket {
    pub(crate) fn record_check(self, result: &CheckResult, version: Option<WorkspaceVersion>) {
        if let Ok(mut state) = self.observer.inner.lock()
            && let Some(turn) = state.active.as_mut()
        {
            turn.checks.record(self.ticket, result, version, now());
        }
    }
}

impl Turn {
    fn finish(self, root: Option<&Path>) -> (Contract, Vec<Evidence>) {
        let end = if self.baseline.is_some() || self.checks.needs_version() {
            root.and_then(WorkspaceVersion::capture)
        } else {
            None
        };
        let mut evidence = self.checks.into_evidence(end.as_ref());
        if let (Some(start), Some(end)) = (self.baseline, end)
            && let Some(files) = start.delta(&end)
        {
            for claim in [ClaimKind::FileChanged, ClaimKind::NoUnrelatedChange] {
                evidence.push(Evidence {
                    claim,
                    source: EvidenceSource::GitDiff {
                        files: files.clone(),
                    },
                    at_unix: now(),
                    detail: String::new(),
                });
            }
        }
        (self.contract, evidence)
    }
}

impl Contract {
    fn judge(self, evidence: Vec<Evidence>) -> (ReportRows, Option<Notice>) {
        if self.claims.is_empty() && !self.unknown {
            return (Vec::new(), None);
        }
        let spec = ContractSpec {
            claims: self.claims,
            context: GateContext {
                claimed_at_unix: now(),
                target_files: self.targets,
            },
        };
        let report = gate::judge(&spec, &evidence);
        let rows = report
            .verdicts
            .iter()
            .map(|v| {
                let status = match v.status {
                    GateStatus::Satisfied => "satisfied",
                    GateStatus::Contradicted => "contradicted",
                    GateStatus::Missing | GateStatus::Stale => "missing",
                };
                let mut details = v.detail.clone();
                for entry in evidence.iter().filter(|e| e.claim == v.claim) {
                    if let EvidenceSource::GitDiff { files } = &entry.source {
                        details.push(format!("本轮 Git 变更 {} 个文件", files.len()));
                        let count = spec.context.target_files.len();
                        if count > 0 {
                            details.push(format!("任务指定 {count} 个文件"));
                        }
                    } else if let EvidenceSource::Reproduction {
                        command,
                        before,
                        after,
                    } = &entry.source
                    {
                        details.push(format!(
                            "{command} 修改前退出码 {before}，修改后退出码 {after}"
                        ));
                    } else if ClaimKind::for_check(&entry.detail) == Some(v.claim) {
                        let id = &entry.detail;
                        details.push(match entry.source {
                            EvidenceSource::ExitCode { code, .. } => format!("{id} 退出码 {code}"),
                            _ => id.clone(),
                        });
                    }
                }
                (
                    v.claim.as_str().to_owned(),
                    status.to_owned(),
                    details.join("，"),
                )
            })
            .collect();
        let status = match report.overall {
            GateStatus::Satisfied if !self.unknown => return (rows, None),
            GateStatus::Satisfied | GateStatus::Missing => "missing",
            GateStatus::Stale => "stale",
            GateStatus::Contradicted => "contradicted",
        };
        let mut gaps = report
            .verdicts
            .iter()
            .filter(|v| v.status != GateStatus::Satisfied)
            .map(|v| format!("{}（{}）", v.claim.as_str(), v.detail.join("、")))
            .collect::<Vec<_>>();
        if self.unknown {
            gaps.push("无法识别的验收条件或路径".into());
        }
        (
            rows,
            Some(Notice {
                level: NoticeLevel::Warning,
                message: format!("[evidence:{status}] 以下条件未验证：{}", gaps.join("、")),
                code: Some("evidence-gate".into()),
            }),
        )
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
