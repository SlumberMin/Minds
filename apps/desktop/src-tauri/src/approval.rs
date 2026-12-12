//! Host-owned approval state: the policy the user configured, and the
//! approvals the runtime is currently blocked on.
//!
//! Both live here because a review is only real when the host holds the data it
//! judges by (ADR-0012). The renderer edits the policy through commands and
//! reads previews back; it never supplies the rules an answer is judged against.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use minds_runtime::approval::{
    ApprovalPolicy, ApprovalPreview, MatchOptions, PendingApproval, Refusal, preview,
};
use minds_runtime::domain::RuntimeEvent;
use tauri::{AppHandle, Manager};

use crate::settings::ShellSettings;

/// How many approvals one session may leave behind. A long session answers
/// hundreds; only recent ones can still be answered, and a stale record is
/// worse than none.
const MAX_PER_SESSION: usize = 64;

/// Every approval the host has seen and not yet forgotten, per session.
/// Non-approval request ids are remembered separately, so an answer that
/// matches neither store is recognizably unknown (and refused) instead of
/// being forwarded unreviewed.
#[derive(Clone, Default)]
pub struct PendingApprovals {
    inner: Arc<Mutex<HashMap<String, Vec<PendingApproval>>>>,
    others: Arc<Mutex<HashMap<String, Vec<String>>>>,
}

impl PendingApprovals {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember an approval as it leaves for the renderer, so the answer that
    /// comes back can be checked against the request the host actually saw.
    pub fn record(&self, session_id: &str, event: &RuntimeEvent) {
        let RuntimeEvent::UiRequested { request } = event else {
            return;
        };
        let Some(approval) = PendingApproval::from_request(request) else {
            // Not a tool approval: remember the id so its answer is known to
            // be a plain forwardable question, not a lost approval.
            let mut others = self.others.lock().expect("pending approvals lock");
            let seen = others.entry(session_id.to_owned()).or_default();
            if !seen.contains(&request.request_id().to_string()) {
                seen.push(request.request_id().to_string());
                const MAX_OTHERS: usize = 256;
                if seen.len() > MAX_OTHERS {
                    let overflow = seen.len() - MAX_OTHERS;
                    seen.drain(..overflow);
                }
            }
            return;
        };
        let mut sessions = self.inner.lock().expect("pending approvals lock");
        let entries = sessions.entry(session_id.to_owned()).or_default();
        entries.retain(|known| known.request_id != approval.request_id);
        entries.push(approval);
        if entries.len() > MAX_PER_SESSION {
            let overflow = entries.len() - MAX_PER_SESSION;
            entries.drain(..overflow);
        }
    }

    pub fn get(&self, session_id: &str, request_id: &str) -> Option<PendingApproval> {
        let sessions = self.inner.lock().expect("pending approvals lock");
        sessions
            .get(session_id)?
            .iter()
            .find(|approval| approval.request_id == request_id)
            .cloned()
    }

    /// Whether this request id is a known non-approval question.
    pub fn is_other_request(&self, session_id: &str, request_id: &str) -> bool {
        self.others
            .lock()
            .expect("pending approvals lock")
            .get(session_id)
            .is_some_and(|seen| seen.iter().any(|known| known == request_id))
    }

    /// Drop one answered approval so it cannot be reviewed (or snapshotted)
    /// a second time.
    pub fn remove(&self, session_id: &str, request_id: &str) {
        let mut sessions = self.inner.lock().expect("pending approvals lock");
        if let Some(entries) = sessions.get_mut(session_id) {
            entries.retain(|approval| approval.request_id != request_id);
        }
    }

    pub fn forget_session(&self, session_id: &str) {
        let mut sessions = self.inner.lock().expect("pending approvals lock");
        sessions.remove(session_id);
        drop(sessions);
        self.others
            .lock()
            .expect("pending approvals lock")
            .remove(session_id);
    }
}

/// The user's approval policy, persisted in Minds' own settings file.
pub struct ApprovalPolicyState {
    policy: Mutex<ApprovalPolicy>,
    directory: Option<PathBuf>,
}

impl ApprovalPolicyState {
    /// Read the stored policy, or the shipped defaults. A table that predates
    /// the current presets takes them unless the user has made them their own.
    pub fn load(directory: Option<PathBuf>) -> Self {
        let stored = directory
            .as_deref()
            .map(ShellSettings::load)
            .and_then(|settings| settings.approval_policy);
        let policy = match stored {
            Some(policy) => ApprovalPolicy {
                mode: policy.mode,
                rules: minds_runtime::approval::upgrade_presets(policy.rules),
                hooks: policy.hooks,
            },
            None => ApprovalPolicy::default(),
        };
        Self {
            policy: Mutex::new(policy),
            directory,
        }
    }

    pub fn get(&self) -> ApprovalPolicy {
        self.policy.lock().expect("approval policy lock").clone()
    }

    /// Replace the policy and write it back, keeping every other setting.
    pub fn replace(&self, policy: ApprovalPolicy) -> std::io::Result<()> {
        {
            let mut current = self.policy.lock().expect("approval policy lock");
            *current = policy.clone();
        }
        let Some(directory) = self.directory.as_deref() else {
            // No config directory means no file to write; the policy still
            // applies for this run, which is what the user just asked for.
            return Ok(());
        };
        ShellSettings::update(directory, |settings| {
            settings.approval_policy = Some(policy.clone());
        })
        .map(|_| ())
    }

    /// Back to the shipped presets; the user's own rules stay in front.
    pub fn reset_presets(&self) -> std::io::Result<ApprovalPolicy> {
        let mut policy = self.get();
        policy.rules = minds_runtime::approval::reset_presets(&policy.rules);
        self.replace(policy.clone())?;
        Ok(policy)
    }
}

/// How paths compare on this machine: `~` needs a home, Windows folds case.
pub fn match_options(app: &AppHandle) -> MatchOptions {
    let home = app
        .path()
        .home_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|error| {
            crate::logging::warn("approval", &format!("no home directory: {error}"));
            String::new()
        });
    MatchOptions::for_home(home)
}

/// What the card may show before the user answers.
pub fn preview_for(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    opts: &MatchOptions,
) -> ApprovalPreview {
    preview(policy, pending, opts)
}

/// Why an answer was refused, in the user's words.
pub fn refusal_message(refusal: &Refusal) -> String {
    match refusal {
        Refusal::UnknownOption { value } => {
            format!("这个答复不是这次审批的选项：{value}")
        }
        Refusal::UnexpectedAnswer => "这个答复无法回答审批请求。".to_owned(),
        Refusal::PathRule { path, rule } => match rule {
            Some(rule) => format!("你的路径规则拒绝 {path}（命中 {rule}）。"),
            None => format!("当前审批模式拒绝写入 {path}。"),
        },
        Refusal::Hook { hook_id, reason } => match reason {
            Some(reason) if !reason.trim().is_empty() => {
                format!("钩子 {hook_id} 拒绝了这个操作：{reason}")
            }
            _ => format!("钩子 {hook_id} 拒绝了这个操作。"),
        },
    }
}

/// Snapshot every existing file an approved write is about to change (audit
/// 2026-12-09: a checkpoint before real OMP tool writes, not only before git
/// discard). Only paths inside an open workspace are recorded, under the same
/// key the file history uses, so the version shows up in that file's history.
/// Best effort: a failed snapshot is logged, never turned into a refusal —
/// the user already approved, and the host does not overrule that.
pub fn snapshot_before_write(
    app: &tauri::AppHandle,
    registry: &std::sync::Mutex<minds_workspace::WorkspaceRegistry>,
    request: &minds_runtime::approval::PendingApproval,
) {
    use minds_runtime::domain::PathAccessKind;
    use tauri::Manager;
    let Ok(directory) = app.path().app_data_dir() else {
        return;
    };
    let store = minds_workspace::checkpoints::CheckpointStore::new(&directory.join("checkpoints"));
    let Ok(registry) = registry.lock() else {
        return;
    };
    for access in request
        .paths
        .iter()
        .filter(|access| access.access == PathAccessKind::Write)
    {
        let Some((workspace_id, relative)) = registry.locate(std::path::Path::new(&access.path))
        else {
            continue;
        };
        let Ok(root) = registry.root(&workspace_id) else {
            continue;
        };
        // A new file has nothing to restore; only existing contents are kept.
        let Ok(contents) = std::fs::read(root.join(&relative)) else {
            continue;
        };
        if store
            .record(&root.to_string_lossy(), &relative, &contents)
            .is_none()
        {
            crate::logging::warn(
                "approval",
                &format!("pre-write snapshot failed: {relative}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime::approval::{PathRuleSet, PolicyMode, preset_rules};
    use minds_runtime::domain::{
        ApprovalChoice, ApprovalIntent, Confidence, PathAccess, PathAccessKind, UiRequest,
    };

    fn approval(request_id: &str) -> RuntimeEvent {
        RuntimeEvent::UiRequested {
            request: UiRequest::Approval {
                request_id: request_id.into(),
                title: "Allow tool: write".into(),
                tool: "write".into(),
                call_id: None,
                choices: vec![ApprovalChoice {
                    id: "Approve".into(),
                    label: "Approve".into(),
                    intent: ApprovalIntent::Approve,
                }],
                paths: vec![PathAccess {
                    path: "c.txt".into(),
                    access: PathAccessKind::Write,
                }],
                confidence: Confidence::Exact,
            },
        }
    }

    #[test]
    fn an_approval_is_remembered_and_a_plain_event_is_not() {
        let pending = PendingApprovals::new();
        pending.record("s1", &approval("req-1"));
        pending.record("s1", &RuntimeEvent::SessionSettled);

        assert!(pending.get("s1", "req-1").is_some());
        assert!(pending.get("s1", "req-2").is_none());
        assert!(pending.get("s2", "req-1").is_none());
    }

    #[test]
    fn forgetting_a_session_drops_its_approvals() {
        let pending = PendingApprovals::new();
        pending.record("s1", &approval("req-1"));
        pending.forget_session("s1");
        assert!(pending.get("s1", "req-1").is_none());
    }

    #[test]
    fn the_oldest_approvals_are_dropped_once_a_session_runs_long() {
        let pending = PendingApprovals::new();
        for index in 0..(MAX_PER_SESSION + 5) {
            pending.record("s1", &approval(&format!("req-{index}")));
        }
        assert!(pending.get("s1", "req-0").is_none());
        assert!(pending.get("s1", "req-4").is_none());
        assert!(pending.get("s1", "req-5").is_some());
    }

    #[test]
    fn a_repeated_request_id_replaces_the_earlier_record() {
        let pending = PendingApprovals::new();
        pending.record("s1", &approval("req-1"));
        pending.record("s1", &approval("req-1"));
        let sessions = pending.inner.lock().expect("lock");
        assert_eq!(sessions.get("s1").map(Vec::len), Some(1));
    }

    #[test]
    fn a_policy_without_a_config_directory_still_applies_for_this_run() {
        let state = ApprovalPolicyState::load(None);
        assert_eq!(state.get().rules.rules.len(), preset_rules().len());

        let stored = ApprovalPolicy {
            mode: PolicyMode::ReadOnly,
            rules: PathRuleSet {
                preset_version: 0,
                customized: false,
                rules: Vec::new(),
            },
            hooks: Vec::new(),
        };
        state.replace(stored).expect("replace");
        let policy = state.get();
        assert_eq!(policy.mode, PolicyMode::ReadOnly);
        // What the caller wrote is what applies; taking newer presets is a
        // load-time decision, not a silent rewrite of someone's table.
        assert!(policy.rules.rules.is_empty());
    }

    #[test]
    fn a_stored_policy_survives_a_reload() {
        let directory =
            std::env::temp_dir().join(format!("minds-approval-{}-reload", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);

        let state = ApprovalPolicyState::load(Some(directory.clone()));
        let mut policy = state.get();
        policy.mode = PolicyMode::Yolo;
        state.replace(policy).expect("save");

        let reloaded = ApprovalPolicyState::load(Some(directory.clone()));
        assert_eq!(reloaded.get().mode, PolicyMode::Yolo);

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn every_refusal_reads_as_a_sentence() {
        for refusal in [
            Refusal::UnknownOption { value: "x".into() },
            Refusal::UnexpectedAnswer,
            Refusal::PathRule {
                path: "/p".into(),
                rule: Some("~/.aws/".into()),
            },
            Refusal::PathRule {
                path: "/p".into(),
                rule: None,
            },
            Refusal::Hook {
                hook_id: "guard".into(),
                reason: None,
            },
        ] {
            assert!(!refusal_message(&refusal).is_empty());
        }
    }
}
