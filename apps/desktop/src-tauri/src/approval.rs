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

/// One table means an id cannot be both a question and an approval. A ticket is
/// reserved during review and enqueue, without holding the lock across either.
#[derive(Clone, Default)]
pub struct PendingApprovals {
    inner: Arc<Mutex<HashMap<String, Vec<Ticket>>>>,
}
struct Ticket {
    id: String,
    approval: Option<PendingApproval>,
    busy: bool,
    identity: Arc<()>,
}

impl PendingApprovals {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, session_id: &str, event: &RuntimeEvent) {
        let RuntimeEvent::UiRequested { request } = event else {
            return;
        };
        let mut sessions = self.inner.lock().expect("pending approvals lock");
        let entries = sessions.entry(session_id.into()).or_default();
        let approval = PendingApproval::from_request(request);
        let id = request.request_id().to_owned();
        entries.retain(|entry| entry.id != id);
        let same_kind = |entry: &&Ticket| entry.approval.is_some() == approval.is_some();
        let limit = if approval.is_some() {
            MAX_PER_SESSION
        } else {
            256
        };
        if entries.iter().filter(same_kind).count() >= limit {
            let Some(index) = entries.iter().position(|e| same_kind(&e) && !e.busy) else {
                return;
            };
            entries.remove(index);
        }
        entries.push(Ticket {
            id,
            approval,
            busy: false,
            identity: Arc::new(()),
        });
    }

    pub fn get(&self, session_id: &str, request_id: &str) -> Option<PendingApproval> {
        let sessions = self.inner.lock().expect("pending approvals lock");
        sessions
            .get(session_id)?
            .iter()
            .find(|e| e.id == request_id)?
            .approval
            .clone()
    }

    /// Unknown and concurrent answers never reach the callback. A failed
    /// delivery releases the reservation for retry, not a second review bypass.
    pub fn dispatch<E>(
        &self,
        session: &str,
        id: &str,
        deliver: impl FnOnce(Option<&PendingApproval>) -> Result<(), E>,
    ) -> Option<Result<(), E>> {
        let (identity, approval) = {
            let mut sessions = self.inner.lock().ok()?;
            let entry = sessions
                .get_mut(session)?
                .iter_mut()
                .find(|e| e.id == id && !e.busy)?;
            entry.busy = true;
            (entry.identity.clone(), entry.approval.clone())
        };
        let result = deliver(approval.as_ref());
        if let Ok(mut sessions) = self.inner.lock()
            && let Some(entries) = sessions.get_mut(session)
            && let Some(i) = entries
                .iter()
                .position(|e| Arc::ptr_eq(&e.identity, &identity))
        {
            if result.is_ok() {
                entries.remove(i);
            } else {
                entries[i].busy = false;
            }
        }
        Some(result)
    }

    pub fn forget_session(&self, session_id: &str) {
        self.inner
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
mod tests;
