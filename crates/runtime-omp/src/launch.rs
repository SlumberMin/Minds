use super::*;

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
pub(super) fn referenced_env_names(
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

/// Run an `omp` CLI subcommand with a 30-second deadline (shared bounded
/// wait in `minds-runtime::console`).
pub(crate) fn cli_output(
    command: &mut std::process::Command,
) -> std::io::Result<std::process::Output> {
    minds_runtime::console::output_bounded(command, std::time::Duration::from_secs(30))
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
    "--system-prompt",
    "--system-prompt-template",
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
    "--system-prompt",
    "--system-prompt-template",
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
