//! Eval runner — drives OMP via RPC to execute eval tasks and judge results.
//!
//! Usage: `cargo run --bin eval-runner -- [--live] [--repeat N] [--tasks TASK_ID...] [--limit N]`
//!        `cargo run --bin eval-runner -- --compare BASE.json CAND.json`
//!
//! Each task runs in an isolated temp directory. With `--live` the runner
//! spawns the real OMP (`$MINDS_OMP_BIN` or `omp` on PATH) in rpc-ui mode
//! with `--approval-mode yolo` (safe: temp dir, disposable), submits the
//! prompt, waits for the turn to settle, then judges the result against the
//! task's criteria (exit-code, file-contains, diff-includes, diff-excludes).
//! Without `--live` it only judges the seed files — a structural check that
//! the judge logic works, NOT a model run; output says so plainly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

mod experiment;
mod metrics;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
struct Task {
    id: String,
    #[allow(dead_code)]
    kind: String,
    #[allow(dead_code)]
    prompt: String,
    #[serde(default)]
    files: HashMap<String, String>,
    judge: Judge,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Judge {
    #[serde(rename = "exit-code")]
    ExitCode { command: String },
    #[serde(rename = "file-contains")]
    FileContains { path: String, text: String },
    #[serde(rename = "diff-includes")]
    DiffIncludes { path: String },
    #[serde(rename = "diff-excludes")]
    DiffExcludes { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskResult {
    pub task_id: String,
    #[serde(default)]
    pub kind: String,
    pub passed: bool,
    pub duration_ms: u64,
    error: Option<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--compare") {
        run_compare(&args);
        return;
    }
    let tasks_dir = PathBuf::from("eval/tasks");
    let mut tasks: Vec<Task> = Vec::new();
    let mut limit: Option<usize> = None;
    let mut repeat: usize = 1;
    let mut filter: Vec<String> = Vec::new();
    let live = args.iter().any(|a| a == "--live");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--limit" => {
                i += 1;
                limit = args.get(i).and_then(|s| s.parse().ok());
            }
            "--repeat" => {
                i += 1;
                repeat = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .filter(|n: &usize| *n >= 1)
                    .unwrap_or(1);
            }
            "--tasks" => {
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    filter.push(args[i].clone());
                    i += 1;
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }

    if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(task) = serde_json::from_str::<Task>(&text)
                && (filter.is_empty() || filter.contains(&task.id))
            {
                tasks.push(task);
            }
        }
    }

    tasks.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(n) = limit {
        tasks.truncate(n);
    }

    println!(
        "Running {} tasks x{} ({})...",
        tasks.len(),
        repeat,
        if live {
            "live omp run"
        } else {
            "structural seed judge — not a model run"
        }
    );
    let mut results: Vec<TaskResult> = Vec::new();
    let mut passed = 0;

    for _repetition in 0..repeat {
        for task in &tasks {
            print!("  {} ... ", task.id);
            let start = Instant::now();
            match run_task(task, live) {
                Ok(true) => {
                    println!("✓");
                    passed += 1;
                    results.push(TaskResult {
                        task_id: task.id.clone(),
                        kind: task.kind.clone(),
                        passed: true,
                        duration_ms: start.elapsed().as_millis() as u64,
                        error: None,
                    });
                }
                Ok(false) => {
                    println!("✗");
                    results.push(TaskResult {
                        task_id: task.id.clone(),
                        kind: task.kind.clone(),
                        passed: false,
                        duration_ms: start.elapsed().as_millis() as u64,
                        error: Some("judge failed".into()),
                    });
                }
                Err(e) => {
                    println!("✗ {e}");
                    results.push(TaskResult {
                        task_id: task.id.clone(),
                        kind: task.kind.clone(),
                        passed: false,
                        duration_ms: start.elapsed().as_millis() as u64,
                        error: Some(e),
                    });
                }
            }
        }
    }

    println!("\n{}/{} passed", passed, results.len());
    let stats = metrics::summarize(&results);
    println!("overall: {}", metrics::format_summary(&stats));
    for (kind, kind_stats) in metrics::by_kind(&results) {
        println!("  {kind}: {}", metrics::format_summary(&kind_stats));
    }
    if repeat > 1 {
        let mut per_task: std::collections::BTreeMap<&str, (usize, usize)> =
            std::collections::BTreeMap::new();
        for result in &results {
            let entry = per_task.entry(result.task_id.as_str()).or_default();
            entry.1 += 1;
            if result.passed {
                entry.0 += 1;
            }
        }
        println!("per-task pass counts over {repeat} runs:");
        for (task_id, (won, total)) in per_task {
            println!("  {task_id}: {won}/{total}");
        }
    }

    // Write results to eval/results.json
    let results_path = PathBuf::from("eval/results.json");
    if let Ok(json) = serde_json::to_string_pretty(&results) {
        let _ = std::fs::write(&results_path, json);
        println!("Results written to {}", results_path.display());
    }
}

fn run_task(task: &Task, live: bool) -> Result<bool, String> {
    // Create a temp directory for this task.
    let temp_dir =
        std::env::temp_dir().join(format!("minds-eval-{}-{}", task.id, std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;

    // Write seed files.
    for (path, content) in &task.files {
        let full_path = temp_dir.join(path);
        if let Some(parent) = full_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&full_path, content).map_err(|e| e.to_string())?;
    }

    if live {
        run_live_prompt(task, &temp_dir)?;
    }

    let result = judge_task(task, &temp_dir)?;

    // Cleanup, unless asked to keep the directory for inspection.
    if std::env::var_os("MINDS_EVAL_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&temp_dir);
    } else {
        eprintln!("[eval] kept {}", temp_dir.display());
    }

    Ok(result)
}

/// Spawn the real runtime in the task's temp directory, submit the prompt,
/// and wait for the turn to settle (bounded). Approval mode is yolo
/// because the directory is disposable and nobody is there to answer a
/// card; the frame receiver is kept alive but unused (prompt_and_wait
/// correlates its own result).
fn run_live_prompt(task: &Task, work_dir: &Path) -> Result<(), String> {
    let binary = std::env::var("MINDS_OMP_BIN").unwrap_or_else(|_| "omp".to_string());
    let mut child = Command::new(&binary)
        .args(["--mode", "rpc-ui", "--approval-mode", "yolo", "--no-title"])
        .current_dir(work_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn {binary}: {e}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "runtime stdout unavailable".to_string())?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "runtime stdin unavailable".to_string())?;
    let (client, _frames) =
        omp_rpc::Client::from_io(stdout, stdin, omp_rpc::ClientOptions::default())
            .map_err(|e| format!("connect {binary}: {e}"))?;
    let prompt = omp_rpc::PromptCommand {
        message: task.prompt.clone(),
        images: None,
        streaming_behavior: None,
    };
    let waited = client.prompt_and_wait(&prompt, std::time::Duration::from_secs(300));
    if std::env::var_os("MINDS_EVAL_DEBUG").is_some() {
        match &waited {
            Ok(turn) => eprintln!("[eval-debug] prompt turn ok: {turn:?}"),
            Err(error) => eprintln!("[eval-debug] prompt turn error: {error}"),
        }
    }
    let _ = client.close();
    let _ = child.kill();
    let _ = child.wait();
    let turn = waited.map_err(|e| format!("prompt failed: {e}"))?;
    // A settled-but-errored turn (provider quota, auth, ...) arrives as Ok
    // with an error status: surface its message instead of letting the
    // judge report a bare "judge failed" that hides the real cause.
    if let Some(result) = &turn.result
        && result.status == omp_rpc::PromptStatus::Error
    {
        let detail = result
            .error
            .as_ref()
            .map(|error| error.message.clone())
            .unwrap_or_else(|| "unknown provider error".to_string());
        return Err(format!("provider error: {detail}"));
    }
    Ok(())
}

fn read_optional(path: PathBuf) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn judge_task(task: &Task, work_dir: &Path) -> Result<bool, String> {
    match &task.judge {
        Judge::ExitCode { command } => {
            // `sh` does not exist on a stock Windows install; use cmd there,
            // matching the shell selection the hooks runner makes.
            let (program, flag) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let status = Command::new(program)
                .arg(flag)
                .arg(command)
                .current_dir(work_dir)
                .status()
                .map_err(|e| e.to_string())?;
            Ok(status.success())
        }
        Judge::FileContains { path, text } => {
            let full_path = work_dir.join(path);
            let content = std::fs::read_to_string(&full_path).map_err(|e| e.to_string())?;
            Ok(content.contains(text))
        }
        Judge::DiffIncludes { path } => {
            // Changed relative to the seed snapshot (or newly created).
            Ok(read_optional(work_dir.join(path)) != task.files.get(path).cloned())
        }
        Judge::DiffExcludes { path } => {
            // Untouched relative to the seed snapshot (still absent counts
            // as untouched; appearing counts as a change).
            Ok(read_optional(work_dir.join(path)) == task.files.get(path).cloned())
        }
    }
}

/// `--compare BASELINE.json CANDIDATE.json`: A/B comparison over two stored
/// result files (each a JSON array of task results as written by a run).
fn run_compare(args: &[String]) {
    let position = args.iter().position(|a| a == "--compare").expect("flag");
    let (Some(base_path), Some(cand_path)) = (args.get(position + 1), args.get(position + 2))
    else {
        eprintln!("usage: eval-runner --compare BASELINE.json CANDIDATE.json");
        std::process::exit(2);
    };
    let load = |path: &str| -> Vec<TaskResult> {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path}: {e}"))
    };
    let baseline = load(base_path);
    let candidate = load(cand_path);
    let base_outcomes: Vec<bool> = baseline.iter().map(|r| r.passed).collect();
    let cand_outcomes: Vec<bool> = candidate.iter().map(|r| r.passed).collect();
    let report = experiment::compare(&base_outcomes, &cand_outcomes);
    println!(
        "baseline: {}/{} passed ({:.1}%), Wilson [{:.3}, {:.3}]",
        report.baseline.passed,
        report.baseline.n,
        report.baseline.rate * 100.0,
        report.baseline.wilson_low,
        report.baseline.wilson_high,
    );
    println!(
        "candidate: {}/{} passed ({:.1}%), Wilson [{:.3}, {:.3}]",
        report.candidate.passed,
        report.candidate.n,
        report.candidate.rate * 100.0,
        report.candidate.wilson_low,
        report.candidate.wilson_high,
    );
    println!(
        "delta: {:+.1}pp, z={:.2}, p={:.3}",
        report.delta * 100.0,
        report.z,
        report.p_value,
    );
    println!("verdict: {}", report.verdict);
}
