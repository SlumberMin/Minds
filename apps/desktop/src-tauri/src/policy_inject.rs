//! Launch profile and per-turn policy. Keep renderable metadata, not a second
//! copy of a user's prompt, files, or recalled memory.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::evidence_observer::EvidenceObserver;
use minds_context_compiler::LedgerEntry;
use minds_intelligence_policy::{PolicyResolver, TaskKind, is_passthrough};
use tauri::Manager;

#[derive(Clone)]
pub(crate) struct LaunchProfile {
    pub prefix: String,
    pub template: Option<PathBuf>,
    pub resolver: Arc<PolicyResolver>,
}

impl LaunchProfile {
    pub fn load<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Self {
        let dir = app.path().app_data_dir().ok();
        let custom = std::env::var_os("MINDS_POLICIES_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                dir.as_deref()
                    .map(minds_intelligence_policy::default_policies_dir)
            });
        let resolver = custom
            .filter(|p| p.join("policy.toml").is_file())
            .and_then(|path| PolicyResolver::load(&path).ok())
            .unwrap_or_else(PolicyResolver::embedded);
        let prefs = dir
            .as_deref()
            .and_then(|base| crate::commands::personality::load(base).ok())
            .unwrap_or_default();
        let template = dir
            .as_deref()
            .and_then(|base| match install_template(base) {
                Ok(path) => Some(path),
                Err(e) => {
                    crate::logging::warn("policy", &format!("内置模板不可写，使用引擎模板：{e}"));
                    None
                }
            });
        Self {
            prefix: format!("{}\n{}", resolver.stable_prefix(), prefs.render()),
            template,
            resolver: Arc::new(resolver),
        }
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.template == other.template && self.prefix == other.prefix
    }
}

fn install_template(dir: &Path) -> std::io::Result<PathBuf> {
    use std::fs;
    static INSTALL: Mutex<()> = Mutex::new(());
    let _guard = INSTALL
        .lock()
        .map_err(|_| std::io::Error::other("template busy"))?;
    let path = dir.join("runtime").join("minds-system.md");
    let source = minds_runtime_omp::OmpAdapter::MINDS_TEMPLATE.as_bytes();
    if fs::read(&path).ok().as_deref() != Some(source) {
        fs::create_dir_all(dir.join("runtime"))?;
        let tmp = path.with_extension("md.tmp");
        fs::write(&tmp, source)?;
        fs::rename(tmp, &path)?;
    }
    Ok(path)
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TurnModel {
    provider: String,
    model_id: String,
    selected: bool,
}

#[derive(Default)]
struct ModelState {
    reported: Option<(String, String)>,
    requested: Option<(String, String)>,
}

impl ModelState {
    fn snapshot(&self) -> Option<TurnModel> {
        let (provider, model_id) = self.reported.clone()?;
        Some(TurnModel {
            provider,
            model_id,
            selected: self.reported == self.requested,
        })
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnPolicy {
    kind: TaskKind,
    inherited: bool,
    capabilities: Vec<String>,
    sources: Vec<LedgerEntry>,
    expected: Vec<String>,
    added_tokens: usize,
    turn_id: Option<String>,
    model: Option<TurnModel>,
    verdicts: Vec<(String, String, String)>,
}

#[derive(Clone)]
pub struct SessionPolicy {
    resolver: Arc<PolicyResolver>,
    last: Arc<Mutex<Option<TurnPolicy>>>,
    model: Arc<Mutex<ModelState>>,
    pub(crate) memory: crate::memory_approval::MemoryApprovals,
}

#[cfg(test)]
impl Default for SessionPolicy {
    fn default() -> Self {
        Self::new(Arc::new(PolicyResolver::embedded()))
    }
}

impl SessionPolicy {
    pub fn new(resolver: Arc<PolicyResolver>) -> Self {
        Self {
            resolver,
            last: Default::default(),
            model: Default::default(),
            memory: Default::default(),
        }
    }
    pub fn last(&self) -> Option<TurnPolicy> {
        self.last.lock().ok()?.clone()
    }
    pub fn requested_model(&self, provider: String, model_id: String) {
        if let Ok(mut state) = self.model.lock() {
            state.requested = Some((provider, model_id));
        }
    }

    pub fn observe(&self, event: &minds_runtime::domain::RuntimeEvent) {
        use minds_runtime::domain::RuntimeEvent;
        match event {
            RuntimeEvent::ModelChanged {
                provider, model_id, ..
            } => {
                if let Ok(mut state) = self.model.lock() {
                    state.reported = Some((provider.clone(), model_id.clone()));
                }
            }
            RuntimeEvent::TurnStarted { turn_id } => {
                if let Ok(mut last) = self.last.lock()
                    && let Some(policy) = last.as_mut()
                    && policy.turn_id.is_none()
                {
                    policy.turn_id = Some(turn_id.clone());
                    policy.model = self.model.lock().ok().and_then(|s| s.snapshot());
                }
            }
            RuntimeEvent::Stopped { .. } => {
                self.memory.reset();
                if let Ok(mut state) = self.model.lock() {
                    *state = ModelState::default();
                }
            }
            _ => {}
        }
    }
    pub fn prepare<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        workspace: Option<String>,
        root: Option<PathBuf>,
        raw: String,
        observer: &EvidenceObserver,
    ) -> String {
        if is_passthrough(&raw) {
            observer.set_claims(Vec::new());
            if let Ok(mut last) = self.last.lock() {
                *last = None;
            }
            return raw;
        }
        let previous = if matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "继续" | "继续吧" | "接着来" | "continue" | "go on"
        ) {
            self.last().map(|p| p.kind)
        } else {
            None
        };
        let bundle = self.resolver.resolve(&raw, previous);
        let (hints, mut capabilities) =
            minds_capability::task_hints(&crate::capability_inject::load(), &raw);
        let context = if bundle.contract.kind == TaskKind::General {
            None
        } else {
            crate::context_inject::compile_for(
                app,
                workspace,
                root,
                &raw,
                bundle.context_budget(&hints),
            )
        };
        let prepared = bundle.assemble(
            &raw,
            &hints,
            context.as_ref().map_or("", |ctx| ctx.text.as_str()),
        );
        if !prepared.included_hints {
            capabilities.clear();
        }
        let sources = context
            .filter(|ctx| prepared.included_context || ctx.text.is_empty())
            .map(|c| c.ledger.layers)
            .unwrap_or_default();
        observer.set_claims_with_targets(bundle.contract.acceptance.clone(), targets(&raw));
        if let Ok(mut last) = self.last.lock() {
            *last = Some(TurnPolicy {
                kind: bundle.contract.kind,
                inherited: previous.is_some(),
                capabilities,
                sources,
                expected: bundle.contract.acceptance,
                added_tokens: prepared.used,
                turn_id: None,
                model: None,
                verdicts: vec![],
            });
        }
        prepared.text
    }
}

/// A change boundary requires an explicit, closed list of relative files.
/// Merely mentioning a source in a question is not a scope declaration.
fn targets(raw: &str) -> Vec<PathBuf> {
    raw.lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("仅修改：")
                .or_else(|| line.trim().strip_prefix("Only edit:"))
        })
        .map(|s| {
            s.split([',', '，', '、'])
                .map(|v| v.trim().trim_matches('\x60'))
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub fn turn_policy(
    registry: tauri::State<'_, crate::policy_registry::PolicyRegistry>,
    session_id: String,
) -> Option<TurnPolicy> {
    let (policy, observer) = registry.get(&session_id)?;
    let mut result = policy.last()?;
    result.verdicts = observer.last_report();
    for (name, _, _) in &mut result.verdicts {
        if let Some(raw) = result.expected.iter().find(|claim| {
            minds_verification::ClaimKind::from_name(claim)
                .is_some_and(|kind| kind.as_str() == name.as_str())
        }) {
            name.clone_from(raw);
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_selection_requires_a_matching_runtime_report() {
        let selected = ("p".to_owned(), "m".to_owned());
        let mut state = ModelState {
            requested: Some(selected.clone()),
            reported: None,
        };
        assert!(state.snapshot().is_none());
        state.reported = Some(("other".to_owned(), "m".to_owned()));
        assert!(!state.snapshot().unwrap().selected);
        state.reported = Some(selected);
        let snapshot = state.snapshot().unwrap();
        state.requested = None;
        assert!(snapshot.selected);
        assert!(!state.snapshot().unwrap().selected);
    }

    #[test]
    fn the_memory_toggle_lives_only_for_its_open_session() {
        let a = SessionPolicy::default();
        let b = SessionPolicy::default();
        a.memory.set_session_override(true);
        assert!(a.clone().memory.session_override_enabled());
        assert!(!b.memory.session_override_enabled());
        a.memory.reset();
        assert!(!a.memory.session_override_enabled());
    }
    #[test]
    fn only_explicit_scope_is_a_target_list() {
        assert!(targets("看看 a.rs 和 b.rs").is_empty());
        assert_eq!(
            targets("仅修改：src/a.rs、src/b.rs"),
            [PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")]
        );
    }
}
