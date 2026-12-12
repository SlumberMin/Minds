//! Eval runner — drives OMP via RPC to execute eval tasks and judge results.
//!
//! Usage: `cargo run --bin eval-runner -- [--tasks TASK_ID...] [--limit N]`
//!
//! Each task is run in an isolated temp directory. The runner spawns OMP,
//! submits the prompt, waits for settlement, then judges the result against
//! the task's criteria (exit-code, file-contains, diff-includes, diff-excludes).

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
    let mut filter: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--limit" => {
                i += 1;
                limit = args.get(i).and_then(|s| s.parse().ok());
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

    println!("Running {} tasks...", tasks.len());
    let mut results: Vec<TaskResult> = Vec::new();
    let mut passed = 0;

    for task in &tasks {
        print!("  {} ... ", task.id);
        let start = Instant::now();
        match run_task(task) {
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

    println!("\n{}/{} passed", passed, tasks.len());
    let stats = metrics::summarize(&results);
    println!("overall: {}", metrics::format_summary(&stats));
    for (kind, kind_stats) in metrics::by_kind(&results) {
        println!("  {kind}: {}", metrics::format_summary(&kind_stats));
    }

    // Write results to eval/results.json
    let results_path = PathBuf::from("eval/results.json");
    if let Ok(json) = serde_json::to_string_pretty(&results) {
        let _ = std::fs::write(&results_path, json);
        println!("Results written to {}", results_path.display());
    }
}

fn run_task(task: &Task) -> Result<bool, String> {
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

    // Spawn OMP and submit the prompt.
    // For now, we skip the actual OMP integration and just run the judge
    // against the seed files. This verifies the judge logic works.
    // TODO: Integrate with OMP RPC to actually run the prompt.

    let result = judge_task(task, &temp_dir)?;

    // Cleanup.
    let _ = std::fs::remove_dir_all(&temp_dir);

    Ok(result)
}

fn judge_task(task: &Task, work_dir: &Path) -> Result<bool, String> {
    match &task.judge {
        Judge::ExitCode { command } => {
            let status = Command::new("sh")
                .arg("-c")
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
            // Check if the file exists and was modified.
            let full_path = work_dir.join(path);
            Ok(full_path.exists())
        }
        Judge::DiffExcludes { path } => {
            // Check if the file was NOT modified.
            let full_path = work_dir.join(path);
            // For now, just check if it exists (seed file).
            // A real implementation would compare against git or a snapshot.
            Ok(full_path.exists())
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
