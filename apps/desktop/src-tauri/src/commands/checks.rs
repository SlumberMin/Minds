//! Project preset checks (issue #10).
//!
//! A workspace offers the checks its own manifests declare — `package.json`
//! scripts named `check`/`test`/`lint`, `cargo test` for a Cargo project. The
//! renderer names a workspace and a check id, never a command line: the host
//! derives the command from files inside the workspace root, so a renderer bug
//! cannot run an arbitrary program. The result is the real exit status.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use minds_workspace::WorkspaceRegistry;
use serde::Serialize;
use tauri::State;

/// Output kept per run; the tail is what explains a failure.
const MAX_OUTPUT: usize = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckPreset {
    pub id: String,
    pub label: String,
    #[serde(skip)]
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub id: String,
    /// `passed` / `failed` / `timed-out` / `not-started`.
    pub status: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub output: String,
}

/// The checks a workspace root declares, in a stable order.
pub fn presets_for(root: &Path) -> Vec<CheckPreset> {
    let mut presets = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join("package.json"))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
    {
        {
            let runner = if root.join("bun.lock").exists() || root.join("bun.lockb").exists() {
                "bun run"
            } else {
                "npm run"
            };
            for name in ["check", "test", "lint"] {
                if value.pointer(&format!("/scripts/{name}")).is_some() {
                    presets.push(CheckPreset {
                        id: format!("script:{name}"),
                        label: format!("{runner} {name}"),
                        command: format!("{runner} {name}"),
                    });
                }
            }
        }
    }
    if root.join("Cargo.toml").exists() {
        presets.push(CheckPreset {
            id: "cargo:test".into(),
            label: "cargo test".into(),
            command: "cargo test".into(),
        });
    }
    presets
}

fn shell(program: &str) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", program]);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("sh");
        command.args(["-c", program]);
        command
    }
}

fn tail(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(MAX_OUTPUT);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

/// Run one preset in `root` and report what actually happened.
pub fn run_preset(root: &Path, preset: &CheckPreset, timeout: Duration) -> CheckResult {
    let started = Instant::now();
    let mut command = shell(&preset.command);
    minds_runtime::console::hide_window(&mut command);
    let spawned = command
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            return CheckResult {
                id: preset.id.clone(),
                status: "not-started".into(),
                exit_code: None,
                duration_ms: 0,
                output: error.to_string(),
            };
        }
    };
    // Drain both pipes on threads so a chatty check cannot block on a full pipe.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut buffer);
            }
            buffer
        })
    };
    let out = drain(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = drain(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let deadline = started + timeout;
    let (status, exit_code) = loop {
        match child.try_wait() {
            Ok(Some(exit)) => {
                let code = exit.code();
                break (if exit.success() { "passed" } else { "failed" }, code);
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break ("timed-out", None);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break ("failed", None),
        }
    };
    let mut bytes = out.join().unwrap_or_default();
    bytes.extend(err.join().unwrap_or_default());
    CheckResult {
        id: preset.id.clone(),
        status: status.into(),
        exit_code,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        output: tail(&bytes),
    }
}

fn root_of(
    registry: &State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: &str,
) -> Result<std::path::PathBuf, String> {
    let registry = registry
        .lock()
        .map_err(|_| "workspace registry lock".to_string())?;
    registry
        .root(workspace_id)
        .map(Path::to_path_buf)
        .map_err(|_| "no such workspace".to_string())
}

#[tauri::command]
pub fn list_project_checks(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
) -> Result<Vec<CheckPreset>, String> {
    Ok(presets_for(&root_of(&registry, &workspace_id)?))
}

#[tauri::command]
pub async fn run_project_check(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    check_id: String,
) -> Result<CheckResult, String> {
    let root = root_of(&registry, &workspace_id)?;
    let preset = presets_for(&root)
        .into_iter()
        .find(|preset| preset.id == check_id)
        .ok_or_else(|| "这个项目没有声明这项检查".to_string())?;
    tauri::async_runtime::spawn_blocking(move || run_preset(&root, &preset, TIMEOUT))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("minds-checks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn presets_come_only_from_declared_scripts() {
        let dir = temp("presets");
        std::fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"test":"x","build":"y"}}"#,
        )
        .expect("write");
        let ids: Vec<_> = presets_for(&dir).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec!["script:test"]);
        std::fs::write(dir.join("Cargo.toml"), "").expect("write");
        assert_eq!(presets_for(&dir).len(), 2);
    }

    #[test]
    fn the_real_exit_status_decides_pass_or_fail() {
        let dir = temp("run");
        let preset = |command: &str| CheckPreset {
            id: "t".into(),
            label: "t".into(),
            command: command.into(),
        };
        let ok = run_preset(&dir, &preset("echo hello"), Duration::from_secs(30));
        assert_eq!(ok.status, "passed");
        assert!(ok.output.contains("hello"));
        let bad = run_preset(&dir, &preset("exit 3"), Duration::from_secs(30));
        assert_eq!(bad.status, "failed");
        assert_eq!(bad.exit_code, Some(3));
    }
}
