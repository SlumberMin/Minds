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

/// Read provider API keys from the credential store and inject them as
/// environment variables. The config file references them by name (e.g.
/// `MINDS_PROVIDER_OPENAI_KEY`); OMP reads the env var first.
///
/// Parses `models.yml` to find provider names, then reads each key from the
/// credential store. Missing keys are silently skipped — OMP will report the
/// auth error at runtime if the provider is actually used.
///
/// Also injects MCP server tokens (e.g. Context7) if they exist in the
/// credential store.
/// Env var names a models.yml `apiKey` field refers to (as opposed to a
/// literal key stored in the file). Only these secret-shaped names are
/// allowed to pass the launch filter below.
fn referenced_env_names(
    providers: &serde_json::Map<String, serde_json::Value>,
) -> std::collections::HashSet<String> {
    providers
        .values()
        .filter_map(|provider| provider.get("apiKey").and_then(serde_json::Value::as_str))
        .filter(|value| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                && value
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        })
        .map(str::to_owned)
        .collect()
}

/// Launch the runtime with a filtered environment: everything from the
/// parent process except secret-shaped variables the config never
/// referenced. Provider keys are then injected explicitly. This keeps
/// ambient credentials (cloud keys, tokens for other tools) out of the
/// runtime process — and therefore out of MCP servers it spawns — while
/// referenced names (including a user's own shell auth env) still pass.
fn apply_filtered_env(command: &mut Command, referenced: &std::collections::HashSet<String>) {
    command.env_clear();
    for (key, value) in std::env::vars_os() {
        let name = key.to_string_lossy();
        if referenced.contains(name.as_ref()) || !security::is_secret_name(&name) {
            command.env(&key, &value);
        }
    }
}

fn inject_provider_env_vars(command: &mut Command) {
    let mut providers: Option<serde_json::Map<String, serde_json::Value>> = None;
    if let Some(config_dir) = config_file::config_directory() {
        let models_path = config_dir.join("models.yml");
        if let Ok(text) = std::fs::read_to_string(&models_path) {
            // models.yml is YAML (providers::insert_provider writes block YAML);
            // JSON is valid YAML subset-wise but flow style parses only as JSON,
            // so try JSON first and fall back to the YAML reader.
            providers = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|value| value.get("providers").and_then(|p| p.as_object().cloned()))
                .or_else(|| {
                    config_file::parse(&text).and_then(|parsed| {
                        parsed
                            .to_json()
                            .get("providers")
                            .and_then(|p| p.as_object().cloned())
                    })
                });
        }
    }
    let referenced = providers
        .as_ref()
        .map(referenced_env_names)
        .unwrap_or_default();
    apply_filtered_env(command, &referenced);
    if let Some(providers) = &providers {
        for name in providers.keys() {
            if let Some((env_name, env_value)) = providers::inject_provider_env_var(name) {
                command.env(env_name, env_value);
            }
        }
    }
    // Also inject MCP server tokens (e.g. Context7).
    if let Some(token) = minds_credential::read("minds:provider:context7") {
        command.env("MINDS_PROVIDER_CONTEXT7_TOKEN", token);
    }
}

/// Run an `omp` CLI subcommand with a 30-second deadline, draining both
/// pipes so a chatty or stuck child can neither block on a full pipe nor
/// hang the caller forever. Used for the config/skills/agents queries,
/// which previously waited on `.output()` unbounded.
pub(crate) fn cli_output(
    command: &mut std::process::Command,
) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command.spawn()?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "omp 命令超时（30 秒）",
                ));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(e);
            }
        }
    };
    Ok(std::process::Output {
        status,
        stdout: out_thread.join().unwrap_or_default(),
        stderr: err_thread.join().unwrap_or_default(),
    })
}

/// OMP's tool approval modes, verified against `cli/flag-tables.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalMode {
    /// Ask for every tool call.
    AlwaysAsk,
    /// Ask once per tool + target, then remember within the session.
    AlwaysAskCached,
    /// Read freely, ask before writes.
    Write,
    /// Never ask.
    Yolo,
}

impl ApprovalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AlwaysAsk => "always-ask",
            Self::AlwaysAskCached => "always-ask-cached",
            Self::Write => "write",
            Self::Yolo => "yolo",
        }
    }
}

/// How to launch the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmpLaunch {
    /// Tool approval mode. Passed explicitly: **OMP's own default does not ask**
    /// (verified by running a write tool with no flag and receiving no approval
    /// frame), so inheriting it would silently auto-approve writes.
    pub approval_mode: ApprovalMode,
    /// Absolute path to the `omp` executable (resolved by `minds_runtime::locate`).
    pub executable: PathBuf,
    /// Working directory for the runtime process.
    pub cwd: Option<PathBuf>,
    /// Provider / model overrides, when the user picked them.
    pub provider: Option<String>,
    pub model: Option<String>,
    /// Session id to open or create.
    pub session_id: Option<String>,
    /// Extra arguments, already filtered by the caller (a deny-list applies).
    pub extra_args: Vec<String>,
    /// Replay the transcript when the runtime attaches.
    ///
    /// The host can already show the transcript by reading the session file, so
    /// the RPC replay is redundant in that case — and it renders every message a
    /// second time. Set to `false` once the file reader owns the initial paint.
    pub replay_history: bool,
    /// Move to this session right after the handshake.
    ///
    /// A pre-started process is launched *without* `--session-id` so it can serve
    /// whichever session the user opens first; `switch_session` then costs 0.25 s
    /// instead of the ~1.1 s a cold start takes.
    pub switch_to: Option<String>,
    /// The app's one tool gateway (ADR-0017). `None` builds a standalone one
    /// over the host tools, for harnesses without an app assembly.
    pub tool_gateway: Option<minds_host_tools::SharedGateway>,
    /// Stable-prefix system prompt (L1–L3, ADR-0019), passed as
    /// `--append-system-prompt`. `None` leaves the runtime default alone.
    pub append_system_prompt: Option<String>,
}

impl OmpLaunch {
    /// Build the runtime command. Public so the argument construction is
    /// testable without spawning anything.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.executable);
        // A GUI binary launching a console program opens a window over the app
        // unless this is set; the runtime is spawned often, so it was visible.
        minds_runtime::console::hide_window(&mut command);
        command.args(["--mode", "rpc-ui"]);
        // User extras go before every host-owned flag below, after passing
        // the deny filter here as well as at the host boundary: if a denied
        // flag ever slipped through, the host's own flags later on the same
        // command line still win.
        let (user_args, _) = filter_user_arguments(&self.extra_args);
        command.args(&user_args);
        // Inject provider API keys from the credential store as environment
        // variables. The config file references them by name (e.g.
        // MINDS_PROVIDER_OPENAI_KEY); OMP reads the env var first.
        inject_provider_env_vars(&mut command);
        if let Some(provider) = &self.provider {
            command.args(["--provider", provider]);
        }
        if let Some(model) = &self.model {
            command.args(["--model", model]);
        }
        if let Some(session_id) = &self.session_id {
            // OMP validates this as a lowercase UUID and exits 0 with a message
            // on stderr otherwise (verified against 19.4.6). Host ids are opaque
            // strings, so a non-UUID is simply not passed: the runtime then
            // starts a fresh session and reports its own id through `bound`.
            if is_lowercase_uuid(session_id) {
                command.args(["--session-id", session_id]);
            }
        }
        if let Some(prompt) = &self.append_system_prompt
            && !prompt.trim().is_empty()
        {
            command.args(["--append-system-prompt", prompt]);
        }
        command.args(["--approval-mode", self.approval_mode.as_str()]);
        // Title generation costs an extra model call and the host shows its own.
        command.arg("--no-title");
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        command
    }

    /// Descriptor for this runtime, before the process reports a version.
    pub fn descriptor(version: Option<String>) -> RuntimeDescriptor {
        RuntimeDescriptor {
            id: "omp".into(),
            kind: minds_runtime::domain::RuntimeKind::Omp,
            display_name: "Oh My Pi".into(),
            version,
            source: minds_runtime::domain::RuntimeSource::System,
            capabilities: minds_runtime::domain::Capabilities {
                streaming: true,
                tool_calls: true,
                interrupt: true,
                ui_requests: true,
                approvals: true,
                session_list: false,
                // OMP emits subagent lifecycle and progress frames, and the
                // conversation view renders them; saying `false` here would make
                // a capability-driven UI hide a panel that works.
                subagents: true,
                model_switch: true,
            },
        }
    }
}

/// Whether `id` is a lowercase UUID as OMP requires for `--session-id`.
///
/// Written out rather than pulled from a crate: the check is positional and
/// exact, and the only consumer is argument construction.
pub fn is_lowercase_uuid(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(byte),
    })
}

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
}

impl OmpAdapter {
    /// Spawn the runtime and start its worker thread.
    ///
    /// The handshake happens on the worker so construction stays cheap; a
    /// failure surfaces as a `Stopped` event with a notice, not a panic.
    pub fn start(launch: OmpLaunch, version: Option<String>) -> Result<Self, StartError> {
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
        let worker_descriptor = descriptor.clone();
        // Echoed back on `bound` before the runtime reports its own id.
        let requested_session = launch.session_id.clone().unwrap_or_default();
        let replay_history = launch.replay_history;
        let switch_to = launch.switch_to.clone();
        let gateway = launch
            .tool_gateway
            .clone()
            .unwrap_or_else(minds_host_tools::standalone_gateway);
        let session_cell = minds_host_tools::SessionCell::default();
        let workspace_cell: minds_host_tools::WorkspaceCell =
            std::sync::Arc::new(std::sync::RwLock::new(launch.cwd.clone()));
        if let Ok(mut cell) = session_cell.write() {
            *cell = switch_to
                .clone()
                .unwrap_or_else(|| requested_session.clone());
        }
        let worker = std::thread::Builder::new()
            .name("omp-runtime".into())
            .spawn(move || {
                let executable = launch.executable.display().to_string();
                let mut command = launch.command();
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
                    let _ = event_tx.send(startup_notice(startup::StartupProblem::Unknown {
                        detail: "runtime closed its pipes".into(),
                    }));
                    let _ = event_tx.send(RuntimeEvent::Stopped {
                        reason: StopReason::Crashed,
                    });
                    return;
                };

                match omp_rpc::Client::from_io(stdout, stdin, omp_rpc::ClientOptions::default()) {
                    Ok((client, frames)) => {
                        // Register host-provided tools (web fetch, notebook edit, etc.)
                        // so the runtime can call them back via host_tool_call.
                        let host_tools = minds_host_tools::build_tools(
                            &gateway,
                            session_cell.clone(),
                            workspace_cell.clone(),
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
                        announce_bound(&client, &event_tx, &requested_session, &session_cell);
                        // The header shows which model a reply came from, and
                        // `model_changed` carries no value, so this is the one
                        // place the model is published.
                        announce_model(&client, &event_tx);
                        run_session(
                            client,
                            frames,
                            worker_descriptor,
                            command_rx,
                            query_rx,
                            event_tx,
                            shutdown_rx,
                            child,
                            stderr,
                            replay_history,
                        )
                    }
                    Err(error) => {
                        // The handshake failed. Give the child a moment to flush
                        // and exit, then read whatever it wrote to stderr.
                        let _ = child.kill();
                        let _ = child.wait();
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
            let _ = worker.join();
        }
    }
}

/// Tell the host which session it is actually attached to.
///
/// The domain contract has a `bound` event precisely so the UI can leave its
/// "connecting" state. It carries the runtime's own id, which only `get_state`
/// knows, but waiting for that round trip before announcing anything would put
/// a needless ~150 ms in front of the first paint. So the bind goes out at
/// once with the id the host asked for, and the real one — plus any title —
/// follows when `get_state` answers. A failure still leaves the view usable,
/// because the first event already moved it out of "connecting".
/// Publish the session's model, read from the runtime's own state.
///
/// `model_changed` is an empty notification, so the value has to come from
/// `get_state`. Called at bind time and after a change.
fn announce_model(client: &omp_rpc::Client, events: &Sender<RuntimeEvent>) {
    let Ok(state) = client.call(&omp_rpc::GetStateCommand {}) else {
        return;
    };
    let Some(model) = state.model else {
        return;
    };
    let _ = events.send(RuntimeEvent::ModelChanged {
        provider: model.provider,
        model_id: model.id,
        model_name: model.name,
        thinking_level: state
            .configured_thinking_level
            .map(thinking_level)
            .or(state.thinking_level.map(effective_thinking_level)),
        thinking_levels: state
            .thinking_levels
            .unwrap_or_default()
            .into_iter()
            .map(thinking_level)
            .collect(),
    });
}

/// Map the runtime's effective selector onto the domain's. `Inherit` means the
/// session has no selector of its own, which reads as `Auto` to the user.
fn effective_thinking_level(level: omp_rpc::ThinkingLevel) -> ThinkingLevel {
    use omp_rpc::ThinkingLevel as Wire;
    match level {
        Wire::Inherit => ThinkingLevel::Auto,
        Wire::Off => ThinkingLevel::Off,
        Wire::Minimal => ThinkingLevel::Minimal,
        Wire::Low => ThinkingLevel::Low,
        Wire::Medium => ThinkingLevel::Medium,
        Wire::High => ThinkingLevel::High,
        Wire::Xhigh => ThinkingLevel::Xhigh,
        Wire::Max => ThinkingLevel::Max,
    }
}

/// Map a selector the user picked onto the domain's. Unknown values are not
/// possible on the wire, so the mapping is total.
fn thinking_level(level: omp_rpc::ConfiguredThinkingLevel) -> ThinkingLevel {
    use omp_rpc::ConfiguredThinkingLevel as Wire;
    match level {
        Wire::Auto | Wire::Inherit => ThinkingLevel::Auto,
        Wire::Off => ThinkingLevel::Off,
        Wire::Minimal => ThinkingLevel::Minimal,
        Wire::Low => ThinkingLevel::Low,
        Wire::Medium => ThinkingLevel::Medium,
        Wire::High => ThinkingLevel::High,
        Wire::Xhigh => ThinkingLevel::Xhigh,
        Wire::Max => ThinkingLevel::Max,
    }
}

/// Map the domain's selector back onto the wire's.
fn wire_thinking_level(level: ThinkingLevel) -> omp_rpc::ConfiguredThinkingLevel {
    use omp_rpc::ConfiguredThinkingLevel as Wire;
    match level {
        ThinkingLevel::Auto => Wire::Auto,
        ThinkingLevel::Off => Wire::Off,
        ThinkingLevel::Minimal => Wire::Minimal,
        ThinkingLevel::Low => Wire::Low,
        ThinkingLevel::Medium => Wire::Medium,
        ThinkingLevel::High => Wire::High,
        ThinkingLevel::Xhigh => Wire::Xhigh,
        ThinkingLevel::Max => Wire::Max,
    }
}

fn announce_bound(
    client: &omp_rpc::Client,
    events: &Sender<RuntimeEvent>,
    requested: &str,
    session_cell: &minds_host_tools::SessionCell,
) {
    let _ = events.send(RuntimeEvent::Bound {
        session: minds_runtime::domain::SessionRef {
            session_id: requested.to_string(),
            cwd: None,
            title: None,
        },
    });
    let Ok(state) = client.call(&omp_rpc::GetStateCommand {}) else {
        return;
    };
    // HostTool calls are audited under the runtime's own id from here on.
    if !state.session_id.is_empty()
        && let Ok(mut cell) = session_cell.write()
    {
        *cell = state.session_id.clone();
    }
    if state.session_id.is_empty() || state.session_id == requested && state.session_name.is_none()
    {
        return;
    }
    let _ = events.send(RuntimeEvent::Bound {
        session: minds_runtime::domain::SessionRef {
            session_id: state.session_id,
            cwd: None,
            title: state.session_name,
        },
    });
}

/// A startup failure as a user-facing notice: cause, then what to do.
fn startup_notice(problem: startup::StartupProblem) -> RuntimeEvent {
    RuntimeEvent::Notice {
        notice: minds_runtime::domain::Notice {
            level: minds_runtime::domain::NoticeLevel::Error,
            message: problem.notice(),
            code: Some("omp.startup".into()),
        },
    }
}

/// The worker loop. Split out so tests can drive it with a fake client.
///
/// `child` and `stderr` are kept so a stream that ends without a `shutdown` can
/// be given a real cause: OMP validates its arguments before opening the RPC
/// channel and then exits 0, so a bad `--session-id` looks exactly like a crash
/// unless its stderr is read.
#[allow(clippy::too_many_arguments)]
fn run_session(
    client: omp_rpc::Client,
    frames: Receiver<omp_rpc::Event>,
    _descriptor: RuntimeDescriptor,
    commands: Receiver<HostCommand>,
    queries: Receiver<QueryJob>,
    events: Sender<RuntimeEvent>,
    shutdown: Receiver<StopReason>,
    mut child: std::process::Child,
    mut stderr: Option<std::process::ChildStderr>,
    replay_history: bool,
) {
    let mut translator = translate::Translator::new();
    let mut open = true;
    let mut exited_normally = false;

    // Replay the transcript unless the host already painted it from the session
    // file — in that case replaying would render every message twice. A failure
    // is reported but not fatal: a fresh session legitimately has no history, and
    // a read error must not stop the user from talking.
    if replay_history {
        match history::read_history(&client) {
            Ok(history) if !history.is_empty() => {
                for event in history {
                    if events.send(event).is_err() {
                        let _ = client.close();
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                }
            }
            Ok(_) => {}
            Err(message) => {
                let _ = events.send(RuntimeEvent::Notice {
                    notice: minds_runtime::domain::Notice {
                        level: minds_runtime::domain::NoticeLevel::Warning,
                        message: format!("无法读取会话历史：{message}"),
                        code: Some("omp.history".into()),
                    },
                });
            }
        }
    }

    // Ask for delta message updates. Without this OMP re-sends every
    // accumulated snapshot it carries on each `message_update`, so a long
    // session's traffic grows with the message, not the update. Delta
    // projection only trims `message_update` frames — start/end keep their
    // payloads, and the adapter reads just the `delta` increments the
    // projection passes through — so rendered output is identical. A failure
    // is non-fatal: OMP defaults to full snapshots.
    let _ = client.call(&SetEventFilterDelta {
        events: None,
        message_updates: Some(omp_rpc::MessageUpdates::Delta),
    });

    while open {
        // Commands from the host.
        while let Ok(command) = commands.try_recv() {
            if let Err(error) = submit_command(&client, &command) {
                let _ = events.send(RuntimeEvent::Notice {
                    notice: minds_runtime::domain::Notice {
                        level: minds_runtime::domain::NoticeLevel::Error,
                        message: error,
                        code: Some("omp.command".into()),
                    },
                });
            }
        }

        // Queries from the host. Each is a blocking round trip, but they are
        // rare and short; answering one delays the next frame poll by that
        // round trip only.
        while let Ok((query, reply)) = queries.try_recv() {
            let _ = reply.send(answer_query(&client, &query));
        }

        if let Ok(reason) = shutdown.try_recv() {
            let _ = events.send(RuntimeEvent::Stopped { reason });
            break;
        }

        // Frames from the runtime.
        match frames.try_recv() {
            Ok(event) => {
                let translated = handle_frame(&client, &mut translator, event);
                for domain_event in translated {
                    if events.send(domain_event).is_err() {
                        open = false;
                        break;
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // The stream ended without a shutdown, so the process is gone
                // or is going. Read its stderr now: that is where OMP reports
                // argument and startup problems.
                let problem = factory_failure(&mut child, stderr.take());
                if let Some(problem) = problem {
                    let _ = events.send(startup_notice(problem));
                    exited_normally = true;
                }
                let _ = events.send(RuntimeEvent::Stopped {
                    reason: StopReason::Crashed,
                });
                open = false;
            }
        }
    }
    let _ = client.close();
    // Dropping a Child does not stop it: kill and reap so a detached runtime
    // can never outlive the session that spawned it. On an already-exited
    // child both calls simply error and are ignored.
    let _ = child.kill();
    let _ = child.wait();
    let _ = exited_normally;
}

/// Classify why the runtime stopped after its event stream ended.
///
/// A clean `shutdown` never reaches this. Anything else is treated as a
/// failure, and the child's stderr is the only place a real reason can come
/// from: validation errors exit 0, so the exit code alone says nothing.
fn factory_failure(
    child: &mut std::process::Child,
    stderr: Option<std::process::ChildStderr>,
) -> Option<startup::StartupProblem> {
    if child.try_wait().ok().flatten().is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let text = stderr
        .map(|mut handle| {
            use std::io::Read;
            let mut buffer = String::new();
            let _ = handle.read_to_string(&mut buffer);
            buffer
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return None;
    }
    Some(startup::classify_startup_failure(&text, ""))
}

/// Translate one wire event into zero or more domain events.
///
/// Visible to tests so the wire→domain mapping can be exercised against
/// recorded frames without a runtime.
pub fn handle_frame(
    client: &omp_rpc::Client,
    translator: &mut translate::Translator,
    event: omp_rpc::Event,
) -> Vec<RuntimeEvent> {
    use omp_rpc::{Event, RpcNotification};

    match event {
        Event::Notification(notification) => match notification {
            RpcNotification::RpcAgentEvent(agent_event) => {
                translate_agent_event(client, translator, agent_event)
            }
            RpcNotification::PromptResult(result) => {
                let status = translate::map_prompt_status(result.status);
                translator.turn_yielded(status).events
            }
            RpcNotification::SessionSettled(_) => translator.session_settled().events,
            RpcNotification::ExtensionUiRequest(request) => {
                // Every UI request must be answered or the runtime's tool call
                // blocks forever. An outcome that needs a cancellation reports
                // the id back so the caller can send it (risk R7).
                let outcome = ui::translate_ui_request(request, &translator.pending_calls());
                let (events, cancel) = ui::apply(translator, outcome);
                if let Some(request_id) = cancel {
                    let _ = client.send(&omp_rpc::RpcInbound::ExtensionUiResponse(
                        omp_rpc::ExtensionUiResponse::CancelUiResponse(omp_rpc::CancelUiResponse {
                            id: request_id,
                            cancelled: omp_rpc::LitTrue,
                            timed_out: None,
                        }),
                    ));
                }
                events
            }
            RpcNotification::Ready(_) => Vec::new(),
            RpcNotification::SubagentLifecycle(lifecycle) => {
                let payload = lifecycle.payload;
                let phase = match payload.status {
                    omp_rpc::SubagentLifecycleStatus::Started => {
                        minds_runtime::domain::SubagentPhase::Started
                    }
                    _ => minds_runtime::domain::SubagentPhase::Finished,
                };
                vec![RuntimeEvent::Subagent {
                    event: minds_runtime::domain::SubagentEvent {
                        subagent_id: payload.id,
                        phase,
                        title: payload.description.or(Some(payload.agent)),
                        status: Some(payload.status.as_str().to_owned()),
                    },
                }]
            }
            RpcNotification::SubagentProgress(progress) => {
                let payload = progress.payload;
                let id = payload
                    .parent_tool_call_id
                    .clone()
                    .unwrap_or_else(|| format!("{}-{}", payload.agent, payload.index));
                let title = payload
                    .assignment
                    .clone()
                    .unwrap_or_else(|| payload.task.chars().take(120).collect());
                vec![RuntimeEvent::Subagent {
                    event: minds_runtime::domain::SubagentEvent {
                        subagent_id: id,
                        phase: minds_runtime::domain::SubagentPhase::Updated,
                        title: Some(title),
                        status: None,
                    },
                }]
            }
            RpcNotification::SubagentEvent(inner) => {
                // The subagent's own session frame: activity ping only; its
                // inner events belong to that session's transcript.
                vec![RuntimeEvent::Subagent {
                    event: minds_runtime::domain::SubagentEvent {
                        subagent_id: inner.payload.id,
                        phase: minds_runtime::domain::SubagentPhase::Updated,
                        title: None,
                        status: None,
                    },
                }]
            }
            // A catalog of slash commands, pushed at startup. Nothing renders it
            // yet (that is the composer's command menu, Phase 3); it is a known
            // frame, not protocol drift, so it produces no event rather than an
            // "unrecognised" warning on every launch.
            RpcNotification::AvailableCommandsUpdate(update) => {
                // 122 commands arrive here at startup. Dropping the frame kept
                // every one of them invisible; the event is what a command menu
                // is built from.
                let commands = update
                    .commands
                    .iter()
                    .map(|command| minds_runtime::domain::SlashCommand {
                        name: command.name.clone(),
                        description: command.description.clone(),
                        argument_hint: command.input.as_ref().and_then(|input| input.hint.clone()),
                        aliases: command.aliases.clone().unwrap_or_default(),
                        source: format!("{:?}", command.source).to_lowercase(),
                    })
                    .collect();
                vec![RuntimeEvent::CommandsAvailable { commands }]
            }
            RpcNotification::ExtensionError(error) => {
                translator
                    .notice(
                        minds_runtime::domain::NoticeLevel::Warning,
                        &error.error,
                        Some("omp.extension".into()),
                    )
                    .events
            }
            other => {
                let wire_type = notification_name(&other);
                translator
                    .unknown(wire_type, serde_json::json!({ "note": "unmodelled frame" }))
                    .events
            }
        },
        Event::UnmatchedResponse(response) => {
            translator
                .notice(
                    minds_runtime::domain::NoticeLevel::Warning,
                    &format!("收到没有对应请求的响应：{}", response.command),
                    Some("omp.unmatched-response".into()),
                )
                .events
        }
        Event::Undecodable { raw, error } => translator
            .notice(
                minds_runtime::domain::NoticeLevel::Warning,
                &format!("无法解析的帧：{error}"),
                Some("omp.undecodable".into()),
            )
            .events
            .into_iter()
            .map(|event| match event {
                RuntimeEvent::Notice { .. } => RuntimeEvent::Unknown {
                    wire_type: "undecodable".into(),
                    payload: raw.clone(),
                },
                other => other,
            })
            .collect(),
    }
}

fn notification_name(notification: &omp_rpc::RpcNotification) -> &'static str {
    use omp_rpc::RpcNotification;
    match notification {
        RpcNotification::SubagentLifecycle(_) => "subagent_lifecycle",
        RpcNotification::SubagentProgress(_) => "subagent_progress",
        RpcNotification::SubagentEvent(_) => "subagent_event",
        RpcNotification::AvailableCommandsUpdate(_) => "available_commands_update",
        RpcNotification::ConfigUpdate(_) => "config_update",
        RpcNotification::SessionInfoUpdate(_) => "session_info_update",
        RpcNotification::RpcFrameError(_) => "rpc_frame_error",
        RpcNotification::Unknown(value) => {
            let _ = value;
            "unknown"
        }
        _ => "other",
    }
}

/// Record every `toolCall` block an assistant message announces, so a later
/// approval select can be associated with the call it belongs to.
fn announce_message_tool_calls(
    translator: &mut translate::Translator,
    message: &omp_rpc::AgentMessage,
) {
    let omp_rpc::AgentMessage::Assistant(assistant) = message else {
        return;
    };
    let Some(content) = &assistant.content else {
        return;
    };
    for block in content {
        let omp_rpc::AssistantContent::ToolCall(call) = block else {
            continue;
        };
        let (Some(id), Some(name)) = (call.id.clone(), call.name.clone()) else {
            continue;
        };
        translator.announce_tool_call(
            id,
            name,
            call.arguments.clone().map(serde_json::Value::Object),
        );
    }
}

fn translate_agent_event(
    client: &omp_rpc::Client,
    translator: &mut translate::Translator,
    event: omp_rpc::RpcAgentEvent,
) -> Vec<RuntimeEvent> {
    use omp_rpc::RpcAgentEvent;

    match event {
        RpcAgentEvent::AgentStart(_) => {
            translator.begin_turn();
            Vec::new()
        }
        // `ModelChangedEvent` is an empty notification: it says the model
        // changed without saying to what. The value comes from `get_state`,
        // which is the only place the runtime reports it.
        // Fetch the new model and emit it so the UI updates.
        RpcAgentEvent::ModelChanged(_) => {
            let Ok(state) = client.call(&omp_rpc::GetStateCommand {}) else {
                return Vec::new();
            };
            let Some(model) = state.model else {
                return Vec::new();
            };
            vec![RuntimeEvent::ModelChanged {
                provider: model.provider,
                model_id: model.id,
                model_name: model.name,
                thinking_level: state
                    .configured_thinking_level
                    .map(thinking_level)
                    .or(state.thinking_level.map(effective_thinking_level)),
                thinking_levels: state
                    .thinking_levels
                    .unwrap_or_default()
                    .into_iter()
                    .map(thinking_level)
                    .collect(),
            }]
        }
        RpcAgentEvent::MessageUpdate(update) => {
            let message_id = update.message_id.unwrap_or_else(|| "streaming".into());
            use omp_rpc::AssistantMessageEvent;
            match update.assistant_message_event {
                AssistantMessageEvent::TextDelta(delta) => {
                    translator
                        .message_delta(
                            &message_id,
                            minds_runtime::domain::MessageRole::Assistant,
                            delta.delta.as_deref(),
                            None,
                        )
                        .events
                }
                AssistantMessageEvent::ThinkingDelta(delta) => {
                    translator
                        .message_delta(
                            &message_id,
                            minds_runtime::domain::MessageRole::Assistant,
                            None,
                            delta.delta.as_deref(),
                        )
                        .events
                }
                // The done frame carries the final message: replace the
                // streamed text with it so any drift from deltas (inline
                // edits, rewrites) is corrected, not accumulated forever.
                AssistantMessageEvent::Done(done) => {
                    let text = done.message.as_ref().and_then(|message| {
                        message.content.as_ref().map(|blocks| {
                            let mut text = String::new();
                            for block in blocks {
                                if let omp_rpc::AssistantContent::Text(part) = block
                                    && let Some(chunk) = &part.text
                                {
                                    text.push_str(chunk);
                                }
                            }
                            text
                        })
                    });
                    match text {
                        Some(text) if !text.is_empty() => {
                            translator
                                .message_complete(
                                    &message_id,
                                    minds_runtime::domain::MessageRole::Assistant,
                                    &text,
                                )
                                .events
                        }
                        _ => Vec::new(),
                    }
                }
                AssistantMessageEvent::Error(error) => {
                    let detail = error
                        .error
                        .as_ref()
                        .and_then(|message| message.error_message.clone())
                        .unwrap_or_else(|| "模型服务返回错误".into());
                    translator
                        .notice(
                            minds_runtime::domain::NoticeLevel::Error,
                            &detail,
                            Some("omp.assistant-error".into()),
                        )
                        .events
                }
                _ => Vec::new(),
            }
        }
        RpcAgentEvent::MessageStart(start) => {
            // A real assistant message announces its tool calls up front, and
            // that announcement — not the execution start — is what the approval
            // arrives against. Without recording it here, every real approval
            // would be classified `Partial`.
            announce_message_tool_calls(translator, &start.message);
            Vec::new()
        }
        RpcAgentEvent::ToolExecutionStart(start) => {
            translator
                .tool_started(&start.tool_call_id, &start.tool_name, start.args)
                .events
        }
        RpcAgentEvent::ToolExecutionUpdate(update) => {
            // Only textual partial results are appended; anything else would
            // need a UI decision this adapter has no business making.
            let chunk = update
                .partial_result
                .as_ref()
                .and_then(|value| value.as_str())
                .map(str::to_owned)
                .unwrap_or_default();
            if chunk.is_empty() {
                return Vec::new();
            }
            translator
                .tool_updated(&update.tool_call_id, &update.tool_name, &chunk)
                .events
        }
        RpcAgentEvent::ToolExecutionEnd(end) => {
            translator
                .tool_finished(
                    &end.tool_call_id,
                    &end.tool_name,
                    end.result.as_ref(),
                    end.is_error.unwrap_or(false),
                )
                .events
        }
        RpcAgentEvent::TurnEnd(end) => {
            // Usage rides on the turn's final message.
            if let omp_rpc::AgentMessage::Assistant(assistant) = &end.message {
                translator.record_usage(translate::usage_report(assistant.usage.as_ref()));
            }
            Vec::new()
        }
        RpcAgentEvent::AgentEnd(_) => Vec::new(),
        RpcAgentEvent::Notice(notice) => {
            translator
                .notice(
                    translate::map_notify_type(notice.level),
                    &notice.message,
                    Some("omp.notice".into()),
                )
                .events
        }
        other => {
            // Intentionally dropped: OMP sends many lifecycle frames
            // (AgentStart/End, TurnStart/End, MessageEnd, AutoCompaction*,
            // CacheWarming*, …) the adapter has nothing UI-visible to do with.
            // A Warning notice here would spam the transcript with the same
            // five discriminants every session — which is exactly what the user
            // saw at 22:17. A new event type that *should* drive the UI gets a
            // new `match` arm; silence is the safe default, not a bug.
            let _ = other;
            Vec::new()
        }
    }
}

/// Send a host command to the runtime.
///
/// UI answers are *host frames*, not commands: they are queued with
/// `Client::send` and never awaited, because the protocol correlates them by
/// request id rather than by a command id.
fn submit_command(client: &omp_rpc::Client, command: &HostCommand) -> Result<(), String> {
    use minds_runtime::domain::UiAnswer;

    match command {
        HostCommand::Prompt { text, images } => {
            // The wire takes `{ type: "image", data: <base64>, mimeType }`, with
            // no provider metadata at all — an earlier note here claimed
            // otherwise and made this look unimplementable.
            let wire_images = translate_images(images)?;
            // `call`, not `prompt_and_wait`: the latter blocks until the whole
            // turn finishes, which would stall the event loop that has to
            // deliver the turn's frames — including approval requests.
            client
                .call(&omp_rpc::PromptCommand {
                    message: text.clone(),
                    images: wire_images,
                    streaming_behavior: None,
                })
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
        HostCommand::Steer { text } => client
            .call(&omp_rpc::SteerCommand {
                message: text.clone(),
                images: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Abort => client
            .call(&omp_rpc::AbortCommand {})
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::NavigateTree {
            entry_id,
            summarize,
        } => client
            .call(&omp_rpc::NavigateTreeCommand {
                entry_id: entry_id.clone(),
                summarize: Some(*summarize),
                custom_instructions: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Fork { entry_id } => client
            .call(&omp_rpc::ForkCommand {
                entry_id: entry_id.clone(),
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Login { provider_id } => client
            .call(&omp_rpc::LoginCommand {
                provider_id: provider_id.clone(),
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Rename { name } => client
            .call(&omp_rpc::SetSessionNameCommand { name: name.clone() })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::SwitchSession { session_id } => client
            .call(&omp_rpc::SwitchSessionCommand {
                session_path: None,
                session_id: Some(session_id.clone()),
                provider: None,
                model_id: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::SwitchModel { provider, model_id } => client
            .call(&omp_rpc::SetModelCommand {
                provider: provider.clone(),
                model_id: model_id.clone(),
                thinking_level: None,
                role: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::SetThinkingLevel { level } => client
            .call(&omp_rpc::SetThinkingLevelCommand {
                level: wire_thinking_level(*level),
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::AnswerUi { answer } => {
            let response = match answer {
                // The wire answer for a `select` is the option's exact label.
                UiAnswer::Choice { request_id, value } | UiAnswer::Text { request_id, value } => {
                    omp_rpc::ExtensionUiResponse::ValueUiResponse(omp_rpc::ValueUiResponse {
                        id: request_id.clone(),
                        value: value.clone(),
                    })
                }
                // An `open_url` request is acknowledged once the user says they
                // are done; the runtime treats the value as "proceed".
                UiAnswer::OpenUrl { request_id } => {
                    omp_rpc::ExtensionUiResponse::ValueUiResponse(omp_rpc::ValueUiResponse {
                        id: request_id.clone(),
                        value: "ok".to_string(),
                    })
                }
                UiAnswer::Confirm { request_id, value } => {
                    omp_rpc::ExtensionUiResponse::ConfirmUiResponse(omp_rpc::ConfirmUiResponse {
                        id: request_id.clone(),
                        confirmed: *value,
                    })
                }
                UiAnswer::Ask {
                    request_id,
                    answers,
                } => omp_rpc::ExtensionUiResponse::AnswersUiResponse(omp_rpc::AnswersUiResponse {
                    id: request_id.clone(),
                    answers: answers
                        .iter()
                        .map(|answer| omp_rpc::AskAnswer {
                            id: answer.id.clone(),
                            selected_options: answer.selected_options.clone(),
                            custom_input: answer.custom_input.clone(),
                        })
                        .collect(),
                }),
                UiAnswer::Form { request_id, data } => {
                    omp_rpc::ExtensionUiResponse::DataUiResponse(omp_rpc::DataUiResponse {
                        id: request_id.clone(),
                        data: data.clone(),
                    })
                }
                UiAnswer::Cancel { request_id } => {
                    omp_rpc::ExtensionUiResponse::CancelUiResponse(omp_rpc::CancelUiResponse {
                        id: request_id.clone(),
                        cancelled: omp_rpc::LitTrue,
                        timed_out: None,
                    })
                }
            };
            client
                .send(&omp_rpc::RpcInbound::ExtensionUiResponse(response))
                .map_err(|error| error.to_string())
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

/// Answer one host query with a blocking round trip to the runtime.
fn answer_query(
    client: &omp_rpc::Client,
    query: &RuntimeQuery,
) -> Result<RuntimeQueryResult, RuntimeError> {
    match query {
        RuntimeQuery::SessionStats => client
            .call(&omp_rpc::GetSessionStatsCommand {})
            .map(|stats| RuntimeQueryResult::Stats(stats_from_wire(&stats)))
            .map_err(|error| RuntimeError::Unsupported(error.to_string())),
        RuntimeQuery::SessionLease { session_ids } => client
            .call(&omp_rpc::GetSessionLeaseCommand {
                session_ids: session_ids.clone(),
            })
            .map(|lease| RuntimeQueryResult::Lease {
                held: lease.held,
                unknown: lease.unknown,
            })
            .map_err(|error| RuntimeError::Unsupported(error.to_string())),
        RuntimeQuery::LoginProviders => client
            .call(&omp_rpc::GetLoginProvidersCommand {})
            .map(|providers| RuntimeQueryResult::LoginProviders(providers_from_wire(&providers)))
            .map_err(|error| RuntimeError::Unsupported(error.to_string())),
    }
}

/// Project the wire's session stats onto the domain shape.
///
/// A pure function so tests can pin the field mapping without a runtime: the
/// stats come from a different command than the turn events, so a renamed wire
/// field would otherwise surface only as zeros in the UI.
fn stats_from_wire(wire: &omp_rpc::SessionStats) -> SessionStats {
    SessionStats {
        session_id: wire.session_id.clone(),
        user_messages: wire.user_messages,
        assistant_messages: wire.assistant_messages,
        tool_calls: wire.tool_calls,
        tool_results: wire.tool_results,
        total_messages: wire.total_messages,
        input_tokens: wire.tokens.input,
        output_tokens: wire.tokens.output,
        cache_read_tokens: wire.tokens.cache_read,
        cache_write_tokens: wire.tokens.cache_write,
        total_tokens: wire.tokens.total,
        reasoning_tokens: wire.tokens.reasoning,
        premium_requests: wire.premium_requests,
        cost: wire.cost,
        context: wire.context_usage.as_ref().map(|usage| ContextUsage {
            tokens: usage.tokens,
            context_window: usage.context_window,
            percent: usage.percent,
        }),
    }
}

/// Project the wire's login providers onto the domain shape.
fn providers_from_wire(wire: &[omp_rpc::LoginProvider]) -> Vec<LoginProvider> {
    wire.iter()
        .map(|provider| LoginProvider {
            id: provider.id.clone(),
            name: provider.name.clone(),
            available: provider.available,
            authenticated: provider.authenticated,
        })
        .collect()
}

/// Arguments a host must never forward to the runtime: they would change how
/// the process is driven, bypassing this adapter (e.g. another protocol mode or
/// an interactive UI). Ported from the omp GUI sidecar's deny-list.
pub const DENIED_ARGUMENTS: &[&str] = &[
    "--mode",
    "--print",
    "-p",
    "--interactive",
    "--acp",
    "--rpc-ui",
    "--continue",
    "--resume",
    "--config",
    // Host-owned flags: letting extras repeat them would override the
    // adapter's own choices (most importantly the approval mode).
    "--approval-mode",
    "--provider",
    "--model",
    "--session-id",
    "--append-system-prompt",
    "--cwd",
];

/// Denied flags that take the following token as their value. Dropping only
/// the flag would leave an orphan value (`--mode json` -> `json`) behind,
/// which the runtime would read as a prompt.
const DENIED_WITH_VALUE: &[&str] = &[
    "--mode",
    "--config",
    "--approval-mode",
    "--provider",
    "--model",
    "--session-id",
    "--append-system-prompt",
    "--cwd",
];

/// Drop denied arguments from user-supplied extras, reporting what was removed
/// so the UI can say so instead of silently ignoring the user.
pub fn filter_user_arguments(extra: &[String]) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut removed = Vec::new();
    let mut index = 0;
    while index < extra.len() {
        let argument = &extra[index];
        // Both `--flag value` and `--flag=value` forms are caught by checking
        // the part before `=`.
        let name = argument.split('=').next().unwrap_or(argument);
        if DENIED_ARGUMENTS.contains(&name) {
            removed.push(argument.clone());
            let has_inline_value = argument.contains('=');
            if !has_inline_value
                && DENIED_WITH_VALUE.contains(&name)
                && let Some(next) = extra.get(index + 1)
                && !next.starts_with('-')
            {
                removed.push(next.clone());
                index += 1;
            }
        } else {
            kept.push(argument.clone());
        }
        index += 1;
    }
    (kept, removed)
}

/// Login providers the runtime knows about, with auth state.
///
/// Asked of the live client rather than read from config: whether a provider is
/// authenticated is runtime state, and `models.yml` only says it exists.
pub fn login_providers(client: &omp_rpc::Client) -> Result<Vec<omp_rpc::LoginProvider>, String> {
    client
        .call(&omp_rpc::GetLoginProvidersCommand {})
        .map_err(|error| error.to_string())
}

/// Convert host image references into the wire's `ImageContent`.
///
/// A `data:` URL carries its own base64 and mime type, so it passes through. A
/// path or a bare `http(s)` URL is sent as `url` — the runtime fetches the latter
/// and rejects the former, which is the runtime's call to make rather than a
/// refusal here that would hide which case it was.
fn translate_images(
    images: &[minds_runtime::domain::ImageRef],
) -> Result<Option<Vec<omp_rpc::ImageContent>>, String> {
    if images.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(images.len());
    for image in images {
        let source = image.source.trim();
        if let Some(rest) = source.strip_prefix("data:") {
            // `data:<mime>;base64,<payload>`
            let (header, payload) = rest
                .split_once(',')
                .ok_or_else(|| "图片的 data URL 缺少逗号".to_string())?;
            let mime = header.strip_suffix(";base64").unwrap_or(header);
            out.push(omp_rpc::ImageContent {
                r#type: Some(omp_rpc::LitImage),
                data: Some(payload.to_string()),
                mime_type: image
                    .mime_type
                    .clone()
                    .or_else(|| (!mime.is_empty()).then(|| mime.to_string())),
                detail: None,
                url: None,
                provider_file: None,
                extra: Default::default(),
            });
            continue;
        }
        if source.starts_with("http://") || source.starts_with("https://") {
            out.push(omp_rpc::ImageContent {
                r#type: Some(omp_rpc::LitImage),
                data: None,
                mime_type: image.mime_type.clone(),
                detail: None,
                url: Some(source.to_string()),
                provider_file: None,
                extra: Default::default(),
            });
            continue;
        }
        // A local path would need reading and base64-encoding here, which the
        // host does not do today; saying so beats sending an unusable payload.
        return Err(format!("暂不支持本地图片路径：{source}"));
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stats projection must not silently reorder wire fields: the stats
    /// come from their own command, so a mix-up surfaces only as wrong numbers.
    #[test]
    fn stats_from_wire_keeps_every_field_in_place() {
        let wire = omp_rpc::SessionStats {
            session_id: "sess-1".into(),
            user_messages: 3,
            assistant_messages: 4,
            tool_calls: 7,
            tool_results: 7,
            total_messages: 14,
            tokens: omp_rpc::TokenUsage {
                input: 100,
                output: 20,
                cache_read: 300,
                cache_write: 40,
                total: 460,
                reasoning: 5,
            },
            premium_requests: 1.5,
            cost: 0.25,
            session_file: None,
            credits: None,
            aiu: None,
            routed_models: None,
            edit_rejections: None,
            context_usage: Some(omp_rpc::ContextUsage {
                tokens: 460,
                context_window: 200_000,
                percent: 0.23,
            }),
        };
        let stats = stats_from_wire(&wire);
        assert_eq!(stats.session_id, "sess-1");
        assert_eq!(stats.user_messages, 3);
        assert_eq!(stats.assistant_messages, 4);
        assert_eq!(stats.tool_calls, 7);
        assert_eq!(stats.tool_results, 7);
        assert_eq!(stats.total_messages, 14);
        assert_eq!(stats.input_tokens, 100);
        assert_eq!(stats.output_tokens, 20);
        assert_eq!(stats.cache_read_tokens, 300);
        assert_eq!(stats.cache_write_tokens, 40);
        assert_eq!(stats.total_tokens, 460);
        assert_eq!(stats.reasoning_tokens, 5);
        assert_eq!(stats.premium_requests, 1.5);
        assert_eq!(stats.cost, 0.25);
        let context = stats.context.expect("context passes through");
        assert_eq!(context.context_window, 200_000);
        assert_eq!(context.percent, 0.23);
    }

    #[test]
    fn providers_from_wire_keeps_login_state() {
        let wire = vec![
            omp_rpc::LoginProvider {
                id: "anthropic".into(),
                name: "Anthropic".into(),
                available: true,
                authenticated: false,
            },
            omp_rpc::LoginProvider {
                id: "openai".into(),
                name: "OpenAI".into(),
                available: false,
                authenticated: true,
            },
        ];
        let providers = providers_from_wire(&wire);
        assert_eq!(providers.len(), 2);
        assert_eq!(providers[0].id, "anthropic");
        assert!(!providers[0].authenticated);
        assert!(providers[1].authenticated);
        assert!(!providers[1].available);
    }

    #[test]
    fn the_command_uses_rpc_ui_not_rpc() {
        let launch = OmpLaunch {
            executable: std::path::PathBuf::from("omp"),
            approval_mode: ApprovalMode::AlwaysAsk,
            cwd: None,
            provider: None,
            model: None,
            session_id: None,
            extra_args: Vec::new(),
            replay_history: true,
            switch_to: None,
            tool_gateway: None,
            append_system_prompt: None,
        };
        let command = launch.command();
        let args: Vec<_> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--mode".to_string()));
        let mode = args
            .iter()
            .position(|argument| argument == "--mode")
            .map(|index| args[index + 1].clone());
        // `rpc` emits no tool approvals, so the whole write path would fail closed.
        assert_eq!(mode.as_deref(), Some("rpc-ui"));
    }

    /// A data URL carries its own base64 and mime type; both must survive,
    /// because the runtime has no other way to know what the bytes are.
    #[test]
    fn a_data_url_image_becomes_wire_base64() {
        let images = vec![minds_runtime::domain::ImageRef {
            source: "data:image/png;base64,iVBORw0KGgo=".into(),
            mime_type: None,
        }];
        let wire = translate_images(&images)
            .expect("translates")
            .expect("some");
        assert_eq!(wire.len(), 1);
        assert_eq!(wire[0].data.as_deref(), Some("iVBORw0KGgo="));
        assert_eq!(wire[0].mime_type.as_deref(), Some("image/png"));
        assert!(wire[0].url.is_none());
    }

    #[test]
    fn an_http_image_is_sent_as_a_url() {
        let images = vec![minds_runtime::domain::ImageRef {
            source: "https://example.com/cat.png".into(),
            mime_type: Some("image/png".into()),
        }];
        let wire = translate_images(&images)
            .expect("translates")
            .expect("some");
        assert_eq!(wire[0].url.as_deref(), Some("https://example.com/cat.png"));
        assert!(wire[0].data.is_none());
    }

    /// A local path is not read here, and saying so is better than sending a
    /// payload the runtime cannot use.
    #[test]
    fn a_local_path_is_refused_with_a_reason() {
        let images = vec![minds_runtime::domain::ImageRef {
            source: "C:/tmp/cat.png".into(),
            mime_type: None,
        }];
        let error = translate_images(&images).expect_err("must refuse");
        assert!(error.contains("本地图片路径"));
    }

    #[test]
    fn no_images_means_no_field_on_the_wire() {
        assert_eq!(translate_images(&[]).expect("ok"), None);
    }

    #[test]
    fn the_command_passes_provider_model_and_session() {
        let launch = OmpLaunch {
            executable: std::path::PathBuf::from("omp"),
            approval_mode: ApprovalMode::AlwaysAsk,
            cwd: Some(std::path::PathBuf::from("/repo")),
            provider: Some("anthropic".into()),
            model: Some("claude".into()),
            session_id: Some("7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6c".into()),
            extra_args: Vec::new(),
            replay_history: true,
            switch_to: None,
            tool_gateway: None,
            append_system_prompt: None,
        };
        let args: Vec<_> = launch
            .command()
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--provider", "anthropic"])
        );
        assert!(args.windows(2).any(|pair| pair == ["--model", "claude"]));
        assert!(
            args.windows(2)
                .any(|pair| { pair == ["--session-id", "7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6c"] })
        );
    }

    /// Verified against OMP 19.4.6: a non-UUID `--session-id` makes it print
    /// `Session id "x" is not a lowercase UUID.` and exit before the handshake,
    /// which the host would otherwise report as a bare crash.
    #[test]
    fn a_non_uuid_session_id_is_not_passed_to_the_runtime() {
        let launch = OmpLaunch {
            executable: std::path::PathBuf::from("omp"),
            approval_mode: ApprovalMode::AlwaysAsk,
            cwd: None,
            provider: None,
            model: None,
            session_id: Some("demo-session".into()),
            extra_args: Vec::new(),
            replay_history: true,
            switch_to: None,
            tool_gateway: None,
            append_system_prompt: None,
        };
        let args: Vec<_> = launch
            .command()
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert!(
            !args.iter().any(|argument| argument == "--session-id"),
            "a non-UUID id must be dropped rather than handed to omp: {args:?}"
        );
    }

    #[test]
    fn only_lowercase_uuids_are_accepted_as_session_ids() {
        assert!(is_lowercase_uuid("7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6c"));
        for rejected in [
            "demo-session",
            "",
            "7F3C2B1A-9D4E-4F5A-8B6C-1D2E3F4A5B6C",
            "7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6",
            "7f3c2b1a9d4e4f5a8b6c1d2e3f4a5b6c",
        ] {
            assert!(!is_lowercase_uuid(rejected), "{rejected} must be rejected");
        }
    }

    #[test]
    fn referenced_env_names_only_collects_env_shaped_apikeys() {
        let providers: serde_json::Map<String, serde_json::Value> = serde_json::from_str(
            r#"{"openai":{"apiKey":"OPENAI_API_KEY"},"local":{"apiKey":"sk-literal"},"x":{"apiKey":"My_Key"}}"#,
        )
        .unwrap();
        let names = referenced_env_names(&providers);
        assert!(names.contains("OPENAI_API_KEY"));
        assert!(!names.contains("sk-literal"));
        assert!(!names.contains("My_Key"));
    }

    #[test]
    fn user_arguments_cannot_override_the_mode() {
        let (kept, removed) = filter_user_arguments(&[
            "--mode".into(),
            "json".into(),
            "--verbose".into(),
            "--config=/etc/x".into(),
        ]);
        assert_eq!(kept, vec!["--verbose".to_string()]);
        assert_eq!(
            removed,
            vec![
                "--mode".to_string(),
                "json".to_string(),
                "--config=/etc/x".to_string()
            ]
        );
    }

    #[test]
    fn the_deny_list_covers_every_alternate_mode() {
        for mode in ["--print", "-p", "--interactive", "--acp", "--rpc-ui"] {
            assert!(DENIED_ARGUMENTS.contains(&mode), "{mode} must be denied");
        }
    }

    #[test]
    fn a_missing_executable_fails_before_spawning() {
        let launch = OmpLaunch {
            executable: std::path::PathBuf::from("Z:/definitely/missing/omp"),
            approval_mode: ApprovalMode::AlwaysAsk,
            cwd: None,
            provider: None,
            model: None,
            session_id: None,
            extra_args: Vec::new(),
            replay_history: true,
            switch_to: None,
            tool_gateway: None,
            append_system_prompt: None,
        };
        match OmpAdapter::start(launch, None) {
            Ok(_) => panic!("must not spawn with a missing executable"),
            Err(error) => assert!(matches!(error, StartError::Spawn(_))),
        }
    }

    #[test]
    fn the_command_always_states_an_approval_mode() {
        // OMP's own default auto-approves writes (verified against the real
        // runtime: a write tool ran with no approval frame). Inheriting that
        // default would silently bypass every approval in Minds, so the flag is
        // always passed, even for the ask modes that are OMP's own default.
        for mode in [
            ApprovalMode::AlwaysAsk,
            ApprovalMode::AlwaysAskCached,
            ApprovalMode::Write,
            ApprovalMode::Yolo,
        ] {
            let launch = OmpLaunch {
                approval_mode: mode,
                executable: std::path::PathBuf::from("omp"),
                cwd: None,
                provider: None,
                model: None,
                session_id: None,
                extra_args: Vec::new(),
                replay_history: true,
                switch_to: None,
                tool_gateway: None,
                append_system_prompt: None,
            };
            let args: Vec<_> = launch
                .command()
                .get_args()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect();
            let position = args
                .iter()
                .position(|argument| argument == "--approval-mode")
                .unwrap_or_else(|| panic!("--approval-mode must always be passed"));
            assert_eq!(args[position + 1], mode.as_str());
        }
    }

    #[test]
    fn the_default_mode_asks_before_writing() {
        // `write` is the product default in the setup wizard (ADR-0007): reads
        // are free, writes need a human.
        assert_eq!(ApprovalMode::Write.as_str(), "write");
    }

    #[test]
    fn descriptors_claim_approval_support() {
        let descriptor = OmpLaunch::descriptor(Some("19.4.6".into()));
        assert!(descriptor.capabilities.approvals);
        assert!(descriptor.capabilities.ui_requests);
        // OMP has no session-list command; the index layer supplies it (risk R1).
        assert!(!descriptor.capabilities.session_list);
    }
}
