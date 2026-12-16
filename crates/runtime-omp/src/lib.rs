//! The OMP runtime adapter.
//!
//! Spawns `omp --mode rpc-ui`, forwards host commands, and translates frames
//! into domain events. The blocking vendored client runs on its own thread; the
//! supervisor-facing side of this adapter is the same `RuntimeAdapter` trait the
//! synthetic adapter implements, so the session manager cannot tell them apart.
//!
//! Why `rpc-ui` and not `rpc`: `--mode rpc` emits no UI requests except a
//! host-issued login, so tool approvals never arrive and every write would fail
//! closed. `rpc-ui` keeps the tool UI channel (see docs/rpc.md §Startup).
//! The vendored `LaunchOptions` hardcodes `--mode rpc`, so the process is built
//! by hand here rather than through it.

use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use minds_runtime::adapter::{RuntimeAdapter, RuntimeError, ShutdownMode};
use minds_runtime::domain::{
    ContextUsage, HostCommand, LoginProvider, RuntimeDescriptor, RuntimeEvent, RuntimeQuery,
    RuntimeQueryResult, SessionStats, StopReason, ThinkingLevel,
};

pub mod agents;
pub mod approval;
pub mod branch_tree;
pub mod config_file;
pub mod history;
mod host_bridge;
pub mod mcp;
pub mod offline_history;
pub mod providers;
pub mod search;
pub mod security;
pub mod session_index;
pub mod settings;
pub mod skills;
pub mod startup;
pub mod translate;
pub mod ui;

pub use session_index::{IndexReport, SessionIndex, SessionSummary, default_sessions_root};

pub use approval::{ApprovalEvidence, ClassifiedUiRequest, PendingToolCall};
pub use host_bridge::SessionToolMode;

mod frames;
mod launch;
mod process;
use process::RuntimeProcess;
mod requests;
mod transport;

pub use frames::{handle_frame, translate_frame};
pub(crate) use launch::cli_output;
pub use launch::{
    ApprovalMode, DENIED_ARGUMENTS, OmpLaunch, filter_user_arguments, is_lowercase_uuid,
};
pub use requests::login_providers;
use requests::{answer_query, submit_command};
use transport::{announce_bound, announce_model, run_session, startup_notice, wire_thinking_level};

#[cfg(test)]
use launch::referenced_env_names;
#[cfg(test)]
use requests::{providers_from_wire, stats_from_wire, translate_images};

/// Why the adapter could not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The executable is missing or not runnable.
    Spawn(String),
    /// The runtime answered but the handshake failed.
    Handshake(String),
    /// The runtime's version is outside `runtime.lock`.
    VersionOutOfRange { found: String, expected: String },
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spawn(message) => write!(f, "cannot start omp: {message}"),
            Self::Handshake(message) => write!(f, "omp handshake failed: {message}"),
            Self::VersionOutOfRange { found, expected } => {
                write!(f, "omp {found} is outside the pinned range {expected}")
            }
        }
    }
}

/// A query forwarded to the worker thread, with the channel its answer goes back on.
type QueryJob = (
    RuntimeQuery,
    Sender<Result<RuntimeQueryResult, RuntimeError>>,
);

/// A live OMP runtime.
pub struct OmpAdapter {
    descriptor: RuntimeDescriptor,
    commands: Sender<HostCommand>,
    queries: Sender<QueryJob>,
    events: Option<Receiver<RuntimeEvent>>,
    shutdown: Sender<StopReason>,
    worker: Option<JoinHandle<()>>,
    process: RuntimeProcess,
}

impl OmpAdapter {
    /// Spawn the runtime and start its worker thread.
    ///
    /// The handshake happens on the worker so construction stays cheap; a
    /// failure surfaces as a `Stopped` event with a notice, not a panic.
    pub fn start(launch: OmpLaunch, version: Option<String>) -> Result<Self, StartError> {
        Self::start_with_template(launch, version, None)
    }

    /// Runtime template syntax is specific to OMP. Both evaluation and the
    /// application write the same bytes to an app-owned location.
    pub const MINDS_TEMPLATE: &'static str = include_str!("../prompts/minds.md");

    pub fn start_with_template(
        launch: OmpLaunch,
        version: Option<String>,
        template: Option<std::path::PathBuf>,
    ) -> Result<Self, StartError> {
        Self::start_with_policy(launch, version, template, None)
    }

    pub fn start_with_policy(
        launch: OmpLaunch,
        version: Option<String>,
        template: Option<std::path::PathBuf>,
        mode: Option<SessionToolMode>,
    ) -> Result<Self, StartError> {
        if !launch.executable.is_file() {
            return Err(StartError::Spawn(format!(
                "{} is not a file",
                launch.executable.display()
            )));
        }

        let (command_tx, command_rx) = channel();
        let (query_tx, query_rx) = channel();
        let (event_tx, event_rx) = channel();
        let (shutdown_tx, shutdown_rx) = channel();

        let descriptor = OmpLaunch::descriptor(version);
        // Echoed back on `bound` before the runtime reports its own id.
        let requested_session = launch.session_id.clone().unwrap_or_default();
        let replay_history = launch.replay_history;
        let switch_to = launch.switch_to.clone();
        let gateway = launch
            .tool_gateway
            .clone()
            .unwrap_or_else(minds_host_tools::standalone_gateway);
        let session_cell = host_bridge::SessionCell::default();
        let workspace_cell: host_bridge::WorkspaceCell =
            std::sync::Arc::new(std::sync::RwLock::new(launch.cwd.clone()));
        if let Ok(mut cell) = session_cell.write() {
            *cell = switch_to
                .clone()
                .unwrap_or_else(|| requested_session.clone());
        }
        let process = RuntimeProcess::default();
        let running = process.clone();
        let worker = std::thread::Builder::new()
            .name("omp-runtime".into())
            .spawn(move || {
                let executable = launch.executable.display().to_string();
                let mut command = launch.command();
                if let Some(path) = template {
                    command.arg("--system-prompt-template").arg(path);
                }
                // OMP writes startup problems to stderr and can still exit 0, so
                // the stream is captured and classified. Without this every
                // failure looks like "the runtime stopped" with no reason, which
                // is exactly what the user would have to guess at.
                let spawned = command
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn();
                let mut child = match spawned {
                    Ok(child) => child,
                    Err(error) => {
                        let _ = event_tx.send(startup_notice(startup::classify_spawn_failure(
                            &executable,
                            &error.to_string(),
                        )));
                        let _ = event_tx.send(RuntimeEvent::Stopped {
                            reason: StopReason::Crashed,
                        });
                        return;
                    }
                };

                let stderr = child.stderr.take();
                let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = event_tx.send(startup_notice(startup::StartupProblem::Unknown {
                        detail: "runtime closed its pipes".into(),
                    }));
                    let _ = event_tx.send(RuntimeEvent::Stopped {
                        reason: StopReason::Crashed,
                    });
                    return;
                };

                if let Err(error) = running.own(child) {
                    let _ = event_tx.send(startup_notice(startup::StartupProblem::Unknown {
                        detail: format!("无法管理引擎进程：{error}"),
                    }));
                    let _ = event_tx.send(RuntimeEvent::Stopped {
                        reason: StopReason::Crashed,
                    });
                    return;
                }
                match omp_rpc::Client::from_io(stdout, stdin, omp_rpc::ClientOptions::default()) {
                    Ok((client, frames)) => {
                        // Register host-provided tools (web fetch, notebook edit, etc.)
                        // so the runtime can call them back via host_tool_call.
                        let host_tools = host_bridge::build_host_tools(
                            &gateway.0,
                            session_cell.clone(),
                            workspace_cell.clone(),
                            mode,
                        );
                        if let Err(error) = client.set_custom_tools(host_tools) {
                            let _ = event_tx.send(RuntimeEvent::Notice {
                                notice: minds_runtime::domain::Notice {
                                    level: minds_runtime::domain::NoticeLevel::Warning,
                                    message: format!("无法注册宿主工具：{error}"),
                                    code: Some("omp.host-tools".into()),
                                },
                            });
                        }
                        // A warm process starts without a session; move it onto
                        // the one the user asked for before anything else.
                        if let Some(session_id) = switch_to.as_deref()
                            && let Err(error) = client.call(&omp_rpc::SwitchSessionCommand {
                                session_path: None,
                                session_id: Some(session_id.to_string()),
                                provider: None,
                                model_id: None,
                            })
                        {
                            let _ = event_tx.send(RuntimeEvent::Notice {
                                notice: minds_runtime::domain::Notice {
                                    level: minds_runtime::domain::NoticeLevel::Warning,
                                    message: format!("无法切换到会话：{error}"),
                                    code: Some("omp.switch".into()),
                                },
                            });
                        }
                        // OMP only accepts a lowercase UUID on `--session-id`
                        // and the host's ids are opaque strings, so the bind is
                        // announced from what the runtime itself reports.
                        announce_bound(
                            &client,
                            &event_tx,
                            &requested_session,
                            &session_cell,
                            launch
                                .cwd
                                .as_ref()
                                .map(|dir| dir.to_string_lossy().into_owned()),
                        );
                        // The header shows which model a reply came from, and
                        // `model_changed` carries no value, so this is the one
                        // place the model is published.
                        announce_model(&client, &event_tx);
                        run_session(
                            client,
                            frames,
                            session_cell,
                            command_rx,
                            query_rx,
                            event_tx,
                            shutdown_rx,
                            running,
                            stderr,
                            replay_history,
                        )
                    }
                    Err(error) => {
                        // The handshake failed. Give the child a moment to flush
                        // and exit, then read whatever it wrote to stderr.
                        running.stop();
                        let stderr_text = stderr
                            .map(|mut handle| {
                                use std::io::Read;
                                let mut buffer = String::new();
                                let _ = handle.read_to_string(&mut buffer);
                                buffer
                            })
                            .unwrap_or_default();
                        let problem =
                            startup::classify_startup_failure(&stderr_text, &error.to_string());
                        let _ = event_tx.send(startup_notice(problem));
                        let _ = event_tx.send(RuntimeEvent::Stopped {
                            reason: StopReason::Crashed,
                        });
                    }
                }
            })
            .map_err(|error| StartError::Spawn(format!("spawn worker thread: {error}")))?;

        Ok(Self {
            descriptor,
            commands: command_tx,
            queries: query_tx,
            events: Some(event_rx),
            shutdown: shutdown_tx,
            worker: Some(worker),
            process,
        })
    }
}

impl RuntimeAdapter for OmpAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError> {
        self.commands
            .send(command)
            .map_err(|_| RuntimeError::Rejected("runtime has stopped".into()))
    }

    fn query(&self, query: RuntimeQuery) -> Result<RuntimeQueryResult, RuntimeError> {
        let (reply, answer) = channel();
        self.queries
            .send((query, reply))
            .map_err(|_| RuntimeError::Rejected("runtime has stopped".into()))?;
        // A generous ceiling instead of blocking forever: if the runtime wedges
        // mid-`call`, the host should see an error rather than a stuck command.
        answer
            .recv_timeout(std::time::Duration::from_secs(15))
            .unwrap_or_else(|_| {
                Err(RuntimeError::Adapter(
                    "runtime did not answer the query".into(),
                ))
            })
    }

    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>> {
        self.events.take()
    }

    fn shutdown(&mut self, _mode: ShutdownMode) -> Result<(), RuntimeError> {
        let _ = self.shutdown.send(StopReason::Shutdown);
        Ok(())
    }
}

impl Drop for OmpAdapter {
    fn drop(&mut self) {
        let _ = self.shutdown.send(StopReason::Shutdown);
        if let Some(worker) = self.worker.take() {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
            while !worker.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            self.process.stop();
            let _ = worker.join();
        }
    }
}

/// The vendored `SetEventFilterCommand` predates the `messageUpdates` field and
/// would drop it on the wire. The vendor must stay byte-identical, so the full
/// frame is built here against the public `Command` trait; the params mirror
/// `SetEventFilterParams` in the vendor.
#[derive(serde::Serialize)]
struct SetEventFilterDelta {
    events: Option<Vec<String>>,
    #[serde(rename = "messageUpdates", skip_serializing_if = "Option::is_none")]
    message_updates: Option<omp_rpc::MessageUpdates>,
}

impl omp_rpc::Command for SetEventFilterDelta {
    const NAME: &'static str = "set_event_filter";
    const TIMEOUT_MS: Option<u64> = None;
    type Output = Option<Vec<String>>;

    fn decode(data: Option<serde_json::Value>) -> Result<Self::Output, serde_json::Error> {
        <omp_rpc::SetEventFilterCommand as omp_rpc::Command>::decode(data)
    }
}

#[cfg(test)]
mod tests;
