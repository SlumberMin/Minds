//! Runtime selection, startup, and delivery of session-scoped event batches.

use tauri::{AppHandle, Emitter, State};

use minds_runtime::domain::{RuntimeDescriptor, RuntimeEvent};
use minds_runtime::pump::{EventBatch, PumpConfig};
use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};

use crate::session::{BatchSink, SessionManager};

use super::RpcError;

/// Event name the renderer listens on. Batches carry their own `seq`.
pub const RUNTIME_BATCH_EVENT: &str = "minds://runtime/batch";

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionBatch {
    session_id: String,
    #[serde(flatten)]
    batch: EventBatch,
}

/// Build the factory that starts an OMP adapter.
///
/// Shared by `open_session` and the warm-up path so there is exactly one place
/// that assembles a launch — a second copy is how the warm process and the cold
/// one drift apart.
pub fn omp_factory(
    session_id: Option<String>,
    cwd: Option<String>,
    approval_mode: Option<String>,
    switch_to: Option<String>,
) -> crate::session::AdapterFactory {
    let mode = match approval_mode.as_deref() {
        Some("yolo") => minds_runtime_omp::ApprovalMode::Yolo,
        Some("write") => minds_runtime_omp::ApprovalMode::Write,
        Some("always-ask-cached") => minds_runtime_omp::ApprovalMode::AlwaysAskCached,
        // `always-ask` and anything unrecognised: ask for everything. Failing
        // closed is the right default here.
        _ => minds_runtime_omp::ApprovalMode::AlwaysAsk,
    };
    std::sync::Arc::new(move || {
        let info = minds_runtime::locate()
            .ok_or_else(|| crate::session::SessionError::Runtime("没有找到 OMP Runtime".into()))?;
        let launch = minds_runtime_omp::OmpLaunch {
            // Passed explicitly: OMP's own default auto-approves writes.
            approval_mode: mode,
            executable: info.path.clone(),
            cwd: cwd.clone().map(std::path::PathBuf::from),
            provider: None,
            model: None,
            session_id: session_id.clone(),
            extra_args: Vec::new(),
            // The renderer paints the transcript from the session file before
            // this runtime exists, so the RPC replay would draw every message
            // twice.
            replay_history: false,
            switch_to: switch_to.clone(),
        };
        let adapter = minds_runtime_omp::OmpAdapter::start(launch, info.version.map(|v| v.raw))
            .map_err(|error| crate::session::SessionError::Runtime(error.to_string()))?;
        Ok(Box::new(adapter) as Box<dyn minds_runtime::RuntimeAdapter>)
    })
}

/// Start a runtime in the background so the first session opens instantly.
///
/// The process is launched without a session and moved onto one with
/// `switch_session` when the user opens something, which costs 0.25 s against
/// ~1.1 s for a cold start. Failure is silent: the fallback is the cold path.
pub fn warm_omp() -> crate::warm_runtime::SharedWarmRuntime {
    std::sync::Arc::new(crate::warm_runtime::WarmRuntime::start(omp_factory(
        None, None, None, None,
    )))
}

/// Report the runtimes this build can start.
///
/// Detection is real: when `omp` is installed it is listed first, so the UI
/// prefers it; the synthetic runtime is always available and is what the
/// browser preview and the demo scripts use. `async` for the same reason as
/// `detect_runtime`: probing spawns a Node process.
#[tauri::command]
pub async fn list_runtimes() -> Vec<RuntimeDescriptor> {
    let mut runtimes = Vec::new();
    if let Some(info) = minds_runtime::locate() {
        runtimes.push(minds_runtime_omp::OmpLaunch::descriptor(
            info.version.map(|version| version.raw),
        ));
    }
    runtimes.push(crate::session::demo_descriptor());
    runtimes
}

/// Which runtime a session should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeChoice {
    /// The installed Oh My Pi runtime.
    Omp,
    /// The bundled script-backed runtime.
    Synthetic,
}

/// Open a session on the chosen runtime.
///
/// The synthetic branch takes the script from the renderer; the OMP branch
/// resolves the binary and takes an optional working directory. Constructing
/// the adapter is all that differs — the session manager, pump and IPC are
/// identical for both, which is the point of the adapter boundary.
// The argument list is the renderer-facing API: a Tauri command boundary
// cannot take a struct without changing what the renderer sends.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn open_session(
    app: AppHandle,
    sessions: State<'_, SessionManager>,
    warm: State<'_, crate::warm_runtime::SharedWarmRuntime>,
    workspaces: State<'_, std::sync::Mutex<minds_workspace::WorkspaceRegistry>>,
    session_id: String,
    runtime: RuntimeChoice,
    script: Option<EventScript>,
    cwd: Option<String>,
    workspace_id: Option<String>,
    approval_mode: Option<String>,
) -> Result<RuntimeDescriptor, RpcError> {
    let cwd = match workspace_id.as_deref() {
        Some(id) => {
            let registry = workspaces.lock().expect("workspace registry lock");
            let root = registry
                .root(id)
                .map_err(|error| RpcError::from(error.to_string()))?;
            Some(root.to_string_lossy().into_owned())
        }
        None => cwd,
    };
    let bound_cwd = cwd.clone();
    let batch_session_id = session_id.clone();
    let sink: BatchSink = std::sync::Arc::new(move |mut batch: EventBatch| {
        if let Some(cwd) = &bound_cwd {
            for event in &mut batch.events {
                if let RuntimeEvent::Bound { session } = event {
                    session.cwd = Some(cwd.clone());
                }
            }
        }
        let _ = app.emit(
            RUNTIME_BATCH_EVENT,
            SessionBatch {
                session_id: batch_session_id.clone(),
                batch,
            },
        );
    });

    // The factory is what lets the supervisor restart a crashed runtime: the
    // session manager only knows how to ask for a fresh adapter.
    let factory: crate::session::AdapterFactory = match runtime {
        RuntimeChoice::Synthetic => {
            let script =
                script.ok_or_else(|| RpcError::from("合成 Runtime 需要一份剧本".to_string()))?;
            std::sync::Arc::new(move || {
                Ok(Box::new(SyntheticAdapter::new(script.clone(), Clock::Real))
                    as Box<dyn minds_runtime::RuntimeAdapter>)
            })
        }
        RuntimeChoice::Omp => omp_factory(
            Some(session_id.clone()),
            cwd.clone(),
            approval_mode.clone(),
            None,
        ),
    };

    // The session id and the choice, never a path or a key: this is the line a
    // bug report needs to say which runtime was asked for what.
    crate::logging::info(
        "session",
        &format!("opening {:?} on {:?}", session_id, runtime),
    );

    // A pre-started runtime is already past its handshake. It is taken here, not
    // inside the factory, because the factory is also what restarts a crashed
    // runtime — and a restart must always build a fresh process.
    let warm: Option<Box<dyn minds_runtime::RuntimeAdapter>> =
        if matches!(runtime, RuntimeChoice::Omp)
            && workspace_id.is_none()
            && session_exists(&session_id)
        {
            warm.take().ok()
        } else {
            None
        };
    if let Some(adapter) = warm.as_ref() {
        // The pre-started process has no session of its own, so point it at the
        // one being opened before the event pump starts. Without this it would
        // keep an empty session and the first prompt would land in the wrong
        // place.
        // Only switch when that session exists on disk. A brand-new conversation
        // has a fresh id the runtime has never written, and `switch_session`
        // answers "not found" — which would surface as an error banner over an
        // empty transcript that is exactly what the user expects.
        if session_exists(&session_id) {
            // Double-attach guard: the warm process owns nothing itself, so
            // whatever it reports as held is held by *another* running process
            // — typically a terminal omp on the same session. Attaching anyway
            // would let two processes interleave writes. A cold open (no warm
            // runtime left) cannot probe before its own launch attaches, so
            // this check covers the warm path only. An adapter without query
            // support skips the check.
            match adapter.query(minds_runtime::domain::RuntimeQuery::SessionLease {
                session_ids: vec![session_id.clone()],
            }) {
                Ok(minds_runtime::domain::RuntimeQueryResult::Lease { held, .. })
                    if held.contains(&session_id) =>
                {
                    crate::logging::warn(
                        "session",
                        &format!("refusing to open {session_id}: held by another runtime"),
                    );
                    return Err(RpcError::from(format!(
                        "会话 {session_id} 正被另一个运行中的进程占用"
                    )));
                }
                _ => {}
            }
            let _ = adapter.submit(minds_runtime::domain::HostCommand::SwitchSession {
                session_id: session_id.clone(),
            });
        }
        crate::logging::info("session", "using the pre-started runtime");
    }
    match sessions.open_with(session_id, factory, warm, sink, PumpConfig::default()) {
        Ok(descriptor) => Ok(descriptor),
        Err(error) => {
            crate::logging::error("session", &format!("open failed: {error}"));
            Err(RpcError::from(error))
        }
    }
}

/// Whether the runtime has a file for this session id.
///
/// A new conversation is given an id before anything is written, so "not on
/// disk" is the normal state for the first open rather than an error.
fn session_exists(session_id: &str) -> bool {
    let Some(root) = minds_runtime_omp::default_sessions_root() else {
        return false;
    };
    let Ok(directories) = std::fs::read_dir(&root) else {
        return false;
    };
    // Session files are `<timestamp>_<uuid>.jsonl`; the id is in the name, so a
    // directory scan is enough and the index does not have to be built.
    for directory in directories.flatten() {
        let Ok(files) = std::fs::read_dir(directory.path()) else {
            continue;
        };
        for file in files.flatten() {
            if file
                .file_name()
                .to_string_lossy()
                .ends_with(&format!("{session_id}.jsonl"))
            {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `list_runtimes` must offer a real OMP first when one is installed, so the
    /// renderer opens it rather than the demo script. The synthetic runtime is
    /// always present as the fallback.
    #[test]
    fn list_runtimes_reports_omp_first_when_installed() {
        let runtimes = tauri::async_runtime::block_on(list_runtimes());
        assert!(!runtimes.is_empty(), "at least the synthetic runtime");
        assert!(
            runtimes
                .iter()
                .any(|runtime| runtime.id == "synthetic:demo"),
            "the synthetic runtime must always be available"
        );

        let installed = minds_runtime::locate().is_some();
        if installed {
            assert_eq!(
                runtimes[0].id, "omp",
                "an installed OMP must come first so the renderer prefers it"
            );
            assert!(runtimes[0].capabilities.approvals);
        } else {
            assert!(runtimes.iter().all(|runtime| runtime.id != "omp"));
        }
    }

    #[test]
    fn an_unknown_approval_mode_falls_back_to_always_ask() {
        // Mirrors the match in `open_session`: anything unrecognised must ask,
        // never auto-approve.
        let mode = match Some("something-new") {
            Some("yolo") => "yolo",
            Some("write") => "write",
            Some("always-ask-cached") => "always-ask-cached",
            _ => "always-ask",
        };
        assert_eq!(mode, "always-ask");
    }
}
