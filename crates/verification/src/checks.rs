//! Project preset checks.
//!
//! A workspace offers the checks its own manifests declare — `package.json`
//! scripts named `check`/`test`/`lint`/`build`, Cargo tests and builds. The
//! command is derived from files inside the workspace root, so a caller bug
//! cannot run an arbitrary program. The result is the real exit status.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

pub const REVIEW_ID: &str = "review:changes";

/// Lines that should never reach a commit.
const REVIEW_MARKERS: &[(&str, &str)] = &[
    ("<<<<<<< ", "冲突标记"),
    (">>>>>>> ", "冲突标记"),
    ("console.log(", "调试输出"),
    ("debugger;", "调试断点"),
    ("dbg!(", "调试输出"),
];

/// Scan the changed files inside the workspace; each finding is `path:line`.
pub fn review_changes(root: &Path) -> CheckResult {
    let started = Instant::now();
    let changes = match minds_git::status(root) {
        Ok(state) => state.changes,
        Err(error) => {
            return CheckResult {
                id: REVIEW_ID.into(),
                status: "not-started".into(),
                exit_code: None,
                duration_ms: 0,
                output: error.to_string(),
            };
        }
    };
    let mut findings = Vec::new();
    for change in changes.iter().filter(|change| !change.outside_workspace) {
        let Ok(text) = std::fs::read_to_string(root.join(&change.path)) else {
            continue;
        };
        for (number, line) in text.lines().enumerate() {
            for (marker, kind) in REVIEW_MARKERS {
                if line.trim_start().starts_with(marker)
                    || (marker.ends_with('(') && line.contains(marker))
                {
                    findings.push(format!("{}:{} {kind}", change.path, number + 1));
                }
            }
        }
    }
    CheckResult {
        id: REVIEW_ID.into(),
        status: if findings.is_empty() {
            "passed"
        } else {
            "failed"
        }
        .into(),
        exit_code: Some(i32::from(!findings.is_empty())),
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        output: if findings.is_empty() {
            format!("已检查 {} 个改动文件，未发现问题。", changes.len())
        } else {
            findings.join("\n")
        },
    }
}

/// Output kept per run; the tail is what explains a failure.
const MAX_OUTPUT: usize = 16 * 1024;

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

impl CheckResult {
    pub fn passed(&self) -> bool {
        self.status == "passed"
    }
}

/// The checks a workspace root declares, in a stable order.
pub fn presets_for(root: &Path) -> Vec<CheckPreset> {
    let mut presets = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join("package.json"))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let runner = if root.join("bun.lock").exists() || root.join("bun.lockb").exists() {
            "bun run"
        } else {
            "npm run"
        };
        for name in ["check", "test", "lint", "build"] {
            if value
                .pointer(&format!("/scripts/{name}"))
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
            {
                presets.push(CheckPreset {
                    id: format!("script:{name}"),
                    label: format!("{runner} {name}"),
                    command: format!("{runner} {name}"),
                });
            }
        }
    }
    if minds_git::is_repository(root) {
        presets.push(CheckPreset {
            id: REVIEW_ID.into(),
            label: "审查改动（冲突标记 / 调试残留）".into(),
            command: String::new(),
        });
    }
    if root.join("Cargo.toml").exists() {
        for name in ["test", "build"] {
            presets.push(CheckPreset {
                id: format!("cargo:{name}"),
                label: format!("cargo {name}"),
                command: format!("cargo {name}"),
            });
        }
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
    // Readers report over a channel so collection after exit/kill can time
    // out gracefully: a killed shell's grandchild may hold the pipe open,
    // and an unbounded join would hang well past the check timeout.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut buffer);
            }
            let _ = tx.send(buffer);
        });
        rx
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
    let collect = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        rx.recv_timeout(Duration::from_millis(500))
            .unwrap_or_default()
    };
    let mut bytes = collect(&out);
    bytes.extend(collect(&err));
    CheckResult {
        id: preset.id.clone(),
        status: status.into(),
        exit_code,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        output: tail(&bytes),
    }
}

/// Run a preset (or the built-in review) by id. `Err` when undeclared.
pub fn run_by_id(root: &Path, check_id: &str, timeout: Duration) -> Result<CheckResult, String> {
    let preset = presets_for(root)
        .into_iter()
        .find(|p| p.id == check_id)
        .ok_or_else(|| "这个项目没有声明这项检查".to_string())?;
    Ok(if preset.id == REVIEW_ID {
        review_changes(root)
    } else {
        run_preset(root, &preset, timeout)
    })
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
            r#"{"scripts":{"test":"x","build":"y","lint":" ","check":true}}"#,
        )
        .expect("write");
        let ids: Vec<_> = presets_for(&dir).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec!["script:test", "script:build"]);
        std::fs::write(dir.join("Cargo.toml"), "").expect("write");
        assert_eq!(presets_for(&dir).len(), 4);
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

    #[test]
    fn review_flags_conflict_markers_and_debug_leftovers_in_changed_files() {
        let dir = temp("review");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .output()
                .expect("git");
        };
        git(&["init", "-b", "main"]);
        std::fs::write(dir.join("clean.ts"), "const a = 1;\n").expect("w");
        assert_eq!(review_changes(&dir).status, "passed");
        std::fs::write(dir.join("bad.ts"), "ok\n<<<<<<< HEAD\nconsole.log(x)\n").expect("w");
        let result = review_changes(&dir);
        assert_eq!(result.status, "failed");
        assert!(result.output.contains("bad.ts:2 冲突标记"));
        assert!(result.output.contains("bad.ts:3 调试输出"));
    }
}
