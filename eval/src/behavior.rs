//! Behavior checks run only in offline calibration, never in live scoring.
//! The public boundary accepts task IDs and loads only build-time fixtures.
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::judge::Proposal;
use crate::task::{Files, Judge, Task};
use anyhow::{Context, Result, bail, ensure};
use minds_runtime::console::{hide_window, wait_bounded};

const VERIFIER: &str = include_str!("../verify.mjs");

pub fn check<'a>(ids: impl Iterator<Item = &'a str>) -> Result<()> {
    let fixtures = crate::task::fixtures()?;
    for id in ids {
        let task = fixtures.get(id).context("缺少内置种子")?;
        if let Judge::Files { .. } = &task.judge {
            let root = task.seed()?;
            ensure!(
                !verify(task, root.path(), &task.files)?,
                "{id} 种子未触发功能失败"
            );
            let controls = crate::controls::for_task(id)?;
            for (proposal, expected) in [(controls.correct, true), (controls.wrong, false)] {
                let mut files = task.files.clone();
                files.extend(serde_json::from_value::<Proposal>(proposal)?.files);
                ensure!(
                    verify(task, root.path(), &files)? == expected,
                    "{id} 功能对照失败"
                );
            }
        }
    }
    Ok(())
}

fn node() -> Command {
    let mut cmd = Command::new("node");
    hide_window(&mut cmd).env_clear();
    for key in ["PATH", "SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd
}

fn command(id: &str) -> Command {
    let mut cmd = node();
    // In particular on Windows, -e and the script must be separate arguments.
    // No shell, no command from a task, no proposal on the command line.
    cmd.args([
        "--no-warnings",
        "--permission",
        "--experimental-vm-modules",
        "--disallow-code-generation-from-strings",
        "--max-old-space-size=64",
        "--input-type=module",
        "-e",
        VERIFIER,
        id,
    ]);
    cmd
}

/// Run the independent behavior check even for the unmodified seed during
/// calibration. A missing binary, broken harness or spurious exit 0 cannot pass.
fn verify(task: &Task, root: &Path, files: &Files) -> Result<bool> {
    let mut child = command(&task.id)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("无法启动 Node 判定器")?;
    let written = child
        .stdin
        .take()
        .context("判定器缺少 stdin")?
        .write_all(&serde_json::to_vec(files)?);
    let output = wait_bounded(child, Duration::from_secs(5))?;
    written?;
    match (output.status.code(), output.stdout.as_slice()) {
        (Some(0), b"pass") => Ok(true),
        (Some(1), b"fail") => Ok(false),
        _ => bail!(
            "判定器异常退出（{}），请检查 Node 版本和题号 {}",
            output.status,
            task.id
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime::console::output_bounded;

    #[test]
    fn windows_and_unix_use_one_argument_for_the_complete_program() {
        let cmd = command("implement-clamp");
        assert_eq!(cmd.get_program(), "node");
        let args: Vec<_> = cmd.get_args().collect();
        let index = args.iter().position(|s| *s == "-e").unwrap();
        assert_eq!(args[index + 1], VERIFIER);
        assert_eq!(args[index + 2], "implement-clamp");
    }

    #[test]
    fn checked_in_tasks_and_controls_match_the_generator() {
        let dir = env!("CARGO_MANIFEST_DIR");
        let result = output_bounded(
            node().current_dir(dir).args([
                "--permission",
                &format!("--allow-fs-read={dir}"),
                "gen_tasks.mjs",
                "--check",
            ]),
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    // Only the checked-in fixtures and reference solutions run their visible
    // smoke tests. Never run a script supplied by a runtime or a live task.
    #[test]
    fn all_debug_smoke_tests_fail_on_seed_and_pass_after_reference_repair() {
        let controls: serde_json::Value =
            serde_json::from_str(include_str!("../controls.json")).unwrap();
        let tasks = crate::task::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut count = 0;
        for task in tasks
            .iter()
            .filter(|t| t.kind == minds_intelligence_policy::TaskKind::Debug)
        {
            count += 1;
            let dir = task.seed().unwrap();
            // On macOS the temporary directory may live under the /var alias.
            // Use the same path Node sees after chdir for its read permission.
            #[cfg(unix)]
            let root = dir.path().canonicalize().unwrap();
            #[cfg(not(unix))]
            let root = dir.path().to_path_buf();
            let smoke = |expected| {
                let output = output_bounded(
                    node().current_dir(&root).args([
                        "--no-warnings",
                        "--permission",
                        "--experimental-strip-types",
                        &format!("--allow-fs-read={}", root.display()),
                        "check.mjs",
                    ]),
                    Duration::from_secs(5),
                )
                .unwrap();
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert_eq!(
                    output.status.code(),
                    Some(expected),
                    "{}: {stderr}",
                    task.id
                );
                // Some broken seeds throw instead of calling process.exit(1).
                match (expected, task.id.as_str()) {
                    (1, "debug-null") => assert!(stderr.contains("TypeError:"), "{stderr}"),
                    (1, "debug-typo") => assert!(stderr.contains("SyntaxError:"), "{stderr}"),
                    _ => assert!(stderr.is_empty(), "{}: {stderr}", task.id),
                }
            };
            smoke(1);
            let fix: Proposal =
                serde_json::from_value(controls[&task.id]["correct"].clone()).unwrap();
            for (name, body) in fix.files {
                assert!(task.files.contains_key(&name) && name.starts_with("src/"));
                std::fs::write(dir.path().join(name), body).unwrap();
            }
            smoke(0);
        }
        assert_eq!(count, 4);
    }
}
