//! Lifecycle hooks: event -> external script -> JSON verdict (migration 4.9).
//!
//! This is a deliberately small subset of the five-vendor convergence recorded
//! in `docs/research/06-harness-mechanics/claude-code.md` §4:
//!
//! - only `command` hooks. `prompt` / `agent` / `http` need an LLM or a network
//!   surface this host does not own;
//! - seven events that Minds can actually produce. The other 26 in Claude's
//!   registry have no counterpart in `RuntimeEvent` and would be dead config;
//! - exit 2 is **not** uniformly "block". The meaning is per-event (see the
//!   table in [`interpret`]), which is the single most common thing to copy
//!   wrong from that ecosystem;
//! - a hook can only tighten. `deny` blocks the host's own approve affordance,
//!   never silently approves an action the runtime meant to ask about.
//!
//! Scripts are user-configured and receive the input as JSON on stdin. All
//! parsing is at this boundary; no untrusted shape reaches the UI.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Events with a real producer in Minds. Serialised kebab-case for configs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    PermissionRequest,
    Stop,
    SessionEnd,
}

impl HookEvent {
    /// Whether `matcher` filters by tool name for this event. Non-tool events
    /// have no tool name to match, so their matcher is ignored rather than
    /// silently disabling the hook.
    pub fn matches_by_tool(self) -> bool {
        matches!(
            self,
            Self::PreToolUse | Self::PostToolUse | Self::PermissionRequest
        )
    }

    /// Whether exit code 2 blocks the flow for this event. The rest of the
    /// registry's exit-2 outcomes are feedback only: Minds has no agentic loop
    /// to stop and no model to hand stderr back to.
    fn exit_two_blocks(self) -> bool {
        matches!(
            self,
            Self::UserPromptSubmit | Self::PreToolUse | Self::PermissionRequest | Self::Stop
        )
    }
}

fn default_timeout() -> u64 {
    10
}

/// One configured script. `command` is passed to the OS shell by the caller's
/// convention; Minds never interpolates user text into it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookSpec {
    pub id: String,
    pub event: HookEvent,
    /// Pipe-separated tool names, `*` or absent = all. Case-sensitive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matcher: Option<String>,
    pub command: String,
    #[serde(default = "default_timeout")]
    pub timeout_s: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
}

impl HookSpec {
    pub fn matches(&self, input: &HookInput) -> bool {
        if self.event != input.event {
            return false;
        }
        if !input.event.matches_by_tool() {
            return true;
        }
        match self.matcher.as_deref() {
            None | Some("") | Some("*") => true,
            Some(pattern) => input
                .tool
                .as_deref()
                .is_some_and(|tool| pattern.split('|').any(|part| part == tool)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookPath {
    pub access: String,
    pub path: String,
}

/// The JSON written to a hook's stdin. Optional fields are omitted, so a
/// script can branch on presence instead of guessing at null semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookInput {
    pub event: HookEvent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<HookPath>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookDecision {
    /// Explicit allow from JSON. Never upgrades a runtime question by itself:
    /// the host still decides whether to send an answer at all.
    Allow,
    Deny,
    /// Continue with the host's own decision.
    Passthrough,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookVerdict {
    pub hook_id: String,
    pub decision: HookDecision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_message: Option<String>,
    /// Spinner text for long hooks; the host maps this to a `Notice`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    pub timed_out: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookReport {
    pub event: HookEvent,
    pub verdicts: Vec<HookVerdict>,
    pub blocked: bool,
}

impl HookReport {
    /// First blocking reason, in spec order. The UI shows this instead of a
    /// generic "blocked" so the user knows which rule fired.
    pub fn deny_reason(&self) -> Option<&str> {
        self.verdicts
            .iter()
            .find(|verdict| verdict.decision == HookDecision::Deny)
            .and_then(|verdict| verdict.reason.as_deref())
    }
}

/// Turn a hook's exit code and output into a domain verdict.
///
/// Exit semantics are per event: 2 blocks `PreToolUse` / `PermissionRequest` /
/// `UserPromptSubmit` / `Stop`, but on `PostToolUse` it is feedback for the
/// model and never stops a tool that already ran. Any other non-zero code is
/// user-visible only. A well-formed JSON body can express `deny` even on exit
/// 0, which mirrors the upstream `permissionDecision` contract.
pub fn interpret(
    event: HookEvent,
    hook_id: String,
    status_message: Option<String>,
    code: i32,
    stdout: &str,
    stderr: &str,
    timed_out: bool,
) -> HookVerdict {
    let parsed: Option<Value> = serde_json::from_str::<Value>(stdout)
        .ok()
        .filter(|value| value.is_object());
    let json_decision = parsed
        .as_ref()
        .and_then(|value| value.get("decision").and_then(Value::as_str))
        .or_else(|| {
            parsed
                .as_ref()
                .and_then(|value| value.get("hookSpecificOutput"))
                .and_then(|value| value.get("permissionDecision"))
                .and_then(Value::as_str)
        });
    let reason = parsed
        .as_ref()
        .and_then(|value| value.get("reason").and_then(Value::as_str))
        .map(str::to_owned);
    let system_message = parsed
        .as_ref()
        .and_then(|value| value.get("systemMessage").and_then(Value::as_str))
        .map(str::to_owned);
    let feedback = if stderr.trim().is_empty() {
        None
    } else {
        Some(stderr.trim().to_owned())
    };

    // Gating events fail closed on timeout: a PermissionRequest/PreToolUse
    // hook that never answered must not silently become an approval.
    let decision =
        if timed_out && matches!(event, HookEvent::PermissionRequest | HookEvent::PreToolUse) {
            HookDecision::Deny
        } else if timed_out {
            HookDecision::Passthrough
        } else if (code == 2 && event.exit_two_blocks()) || json_decision == Some("deny") {
            HookDecision::Deny
        } else {
            HookDecision::Passthrough
        };

    HookVerdict {
        hook_id,
        decision,
        reason: reason.or_else(|| {
            if timed_out {
                Some("hook timed out".to_owned())
            } else if decision == HookDecision::Deny {
                Some(feedback.clone().unwrap_or_default())
            } else {
                None
            }
        }),
        system_message: system_message
            .or(feedback.filter(|_| code != 0 && code != 2 || !event.exit_two_blocks())),
        status_message,
        timed_out,
    }
}

/// Run a configured command through the platform shell: hook commands are
/// shell strings with arguments and pipes, not single executable paths.
fn shell_command(program: &str) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", program]);
        command
    }
    #[cfg(unix)]
    {
        let mut command = Command::new("sh");
        command.args(["-c", program]);
        command
    }
}

fn run_one(spec: &HookSpec, input: &HookInput) -> HookVerdict {
    let payload = serde_json::to_vec(input).unwrap_or_default();
    let mut child = match shell_command(&spec.command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            let gating = matches!(
                input.event,
                HookEvent::PermissionRequest | HookEvent::PreToolUse
            );
            return HookVerdict {
                hook_id: spec.id.clone(),
                decision: if gating {
                    HookDecision::Deny
                } else {
                    HookDecision::Passthrough
                },
                reason: gating.then(|| format!("hook {} could not start: {error}", spec.id)),
                system_message: Some(format!("hook {} could not start: {error}", spec.id)),
                status_message: spec.status_message.clone(),
                timed_out: false,
            };
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&payload);
    }
    // Drain both pipes on threads: a hook that writes more than a pipe buffer
    // holds would otherwise block until the timeout and lose its verdict.
    let stdout_thread = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_thread = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + Duration::from_secs(spec.timeout_s.max(1));
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(_) => break,
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            drop(stdout_thread);
            drop(stderr_thread);
            // One source of truth for the verdict, including the timeout reason.
            return interpret(
                input.event,
                spec.id.clone(),
                spec.status_message.clone(),
                0,
                "",
                "",
                true,
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let code = child
        .wait()
        .ok()
        .and_then(|status| status.code())
        .unwrap_or(-1);
    let stdout_bytes = stdout_thread
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_thread
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();
    interpret(
        input.event,
        spec.id.clone(),
        spec.status_message.clone(),
        code,
        &stdout,
        &stderr,
        false,
    )
}

/// Run matching specs in order. The first deny short-circuits, mirroring
/// upstream's "exit 2 stops the chain" while keeping every earlier verdict for
/// the diagnostic panel.
pub fn run_hooks(specs: &[HookSpec], input: &HookInput) -> HookReport {
    let mut verdicts = Vec::new();
    let mut blocked = false;
    for spec in specs {
        if !spec.matches(input) {
            continue;
        }
        let verdict = run_one(spec, input);
        blocked |= verdict.decision == HookDecision::Deny;
        verdicts.push(verdict);
        if blocked {
            break;
        }
    }
    HookReport {
        event: input.event,
        verdicts,
        blocked,
    }
}

#[cfg(test)]
mod tests;
