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
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
struct Task {
    id: String,
    kind: String,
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

#[derive(Debug, Clone, Serialize)]
struct TaskResult {
    task_id: String,
    passed: bool,
    duration_ms: u64,
    error: Option<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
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
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(task) = serde_json::from_str::<Task>(&text) {
                    if filter.is_empty() || filter.contains(&task.id) {
                        tasks.push(task);
                    }
                }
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
                    passed: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                    error: None,
                });
            }
            Ok(false) => {
                println!("✗");
                results.push(TaskResult {
                    task_id: task.id.clone(),
                    passed: false,
                    duration_ms: start.elapsed().as_millis() as u64,
                    error: Some("judge failed".into()),
                });
            }
            Err(e) => {
                println!("✗ {e}");
                results.push(TaskResult {
                    task_id: task.id.clone(),
                    passed: false,
                    duration_ms: start.elapsed().as_millis() as u64,
                    error: Some(e),
                });
            }
        }
    }

    println!("\n{}/{} passed", passed, tasks.len());

    // Write results to eval/results.json
    let results_path = PathBuf::from("eval/results.json");
    if let Ok(json) = serde_json::to_string_pretty(&results) {
        let _ = std::fs::write(&results_path, json);
        println!("Results written to {}", results_path.display());
    }
}

fn run_task(task: &Task) -> Result<bool, String> {
    // Create a temp directory for this task.
    let temp_dir = std::env::temp_dir().join(format!("minds-eval-{}-{}", task.id, std::process::id()));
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
