//! Reasoning-policy injection (ADR-0019): L1–L3 stable prefix at launch,
//! L4 task contract prepended to the first prompt of a submission, and the
//! resolver shared with the `policy.get` host tool.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use minds_intelligence_policy::{PolicyBundle, PolicyResolver};
use tauri::Manager;

use crate::evidence_observer::EvidenceObserver;

/// The stable prefix injected via `--append-system-prompt` at launch: the
/// base reasoning rules. Byte-stable for a given build (acceptance §4.13).
pub fn stable_prefix() -> String {
    let bundle = PolicyResolver::embedded().resolve("session", None);
    bundle.task_layer
}

fn resolver() -> PolicyResolver {
    static RESOLVER: OnceLock<PolicyResolver> = OnceLock::new();
    RESOLVER
        .get_or_init(|| {
            if let Ok(dir) = std::env::var("MINDS_POLICIES_DIR").map(PathBuf::from)
                && let Ok(r) = PolicyResolver::load(&dir)
            {
                return r;
            }
            PolicyResolver::embedded()
        })
        .clone()
}

/// Per-session policy state kept by the host: the last resolved bundle and
/// the evidence observer, so a submission's contract feeds the gate.
#[derive(Clone, Default)]
pub struct SessionPolicy {
    inner: Arc<Mutex<SessionPolicyInner>>,
}

#[derive(Default)]
struct SessionPolicyInner {
    last: Option<PolicyBundle>,
}

impl SessionPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolve the policy for a prompt, remember it, and return the text to
    /// actually submit (contract block + original prompt).
    pub fn prepare(&self, prompt: &str, observer: &EvidenceObserver) -> String {
        let bundle = resolver().resolve(prompt, None);
        observer.set_claims(bundle.contract.acceptance.clone());
        if let Ok(mut inner) = self.inner.lock() {
            inner.last = Some(bundle.clone());
        }
        format!("{}\n\n{}", bundle.contract.render_block(), prompt)
    }

    #[allow(dead_code)]
    pub fn last(&self) -> Option<PolicyBundle> {
        self.inner.lock().ok().and_then(|i| i.last.clone())
    }
}

/// Attach the per-session policy/observer pair to the app for `open_session`.
pub fn attach<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    session_id: &str,
    workspace_root: Option<PathBuf>,
) -> (SessionPolicy, EvidenceObserver) {
    let policy = SessionPolicy::new();
    let observer = EvidenceObserver::new(workspace_root);
    {
        use tauri::Manager;
        app.state::<crate::policy_registry::PolicyRegistry>()
            .insert(session_id, policy.clone(), observer.clone());
    }
    (policy, observer)
}

/// Resolve the policies directory under the app data dir (for `policy.get`).
#[allow(dead_code)]
pub fn policies_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    if let Ok(dir) = std::env::var("MINDS_POLICIES_DIR") {
        return PathBuf::from(dir);
    }
    app.path()
        .app_data_dir()
        .map(|d| minds_intelligence_policy::default_policies_dir(&d))
        .unwrap_or_else(|_| PathBuf::from("policies"))
}
