//! Offline benchmark (architecture §4.13, no model calls): for every task in
//! `eval/tasks`, seed its files into a temp dir, build the repo map, compile
//! the L5 context at several budgets and assert the overrun rate is 0.
//! Prints a per-budget summary (`cargo test -- --nocapture`).

use std::path::{Path, PathBuf};

use minds_context_compiler::{CompileRequest, Layer, compile, estimate_tokens};

const BUDGETS: [usize; 4] = [100, 200, 400, 800];

fn tasks_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/tasks")
}

fn seed(task: &serde_json::Value, id: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("minds-ctx-bench-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if let Some(files) = task["files"].as_object() {
        for (rel, body) in files {
            let path = dir.join(rel);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(&path, body.as_str().unwrap_or_default()).expect("write");
        }
    }
    dir
}

/// Pressure case: the Minds `crates/` tree yields far more candidates than
/// any budget, so the compiler must drop items and still never overrun.
#[test]
fn large_repo_forces_trimming_without_overrun() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let map = minds_code_intel::StructuralIndex::build(&root).render_map(&[], 8000);
    let items: Vec<String> = map
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    let raw = estimate_tokens(&items.join("\n"));
    println!(
        "pressure: {} candidate lines, raw {raw} tokens",
        items.len()
    );
    for budget in BUDGETS {
        let out = compile(&CompileRequest {
            layers: vec![Layer {
                name: "repo-map".into(),
                items: items.clone(),
                max_tokens: Some(budget / 2),
                module: None,
            }],
            budget,
            modules: None,
        });
        let dropped = out.ledger.layers[0].dropped;
        println!(
            "  budget {budget:>4}: used {:>4}, dropped {dropped}",
            out.ledger.used
        );
        assert_eq!(out.ledger.used, estimate_tokens(&out.text));
        assert!(out.ledger.used <= budget / 2);
        if raw > budget {
            assert!(dropped > 0, "budget {budget} should force trimming");
        }
    }
}

#[test]
fn benchmark_tasks_never_overrun_budget() {
    let mut entries: Vec<_> = std::fs::read_dir(tasks_dir())
        .expect("eval/tasks")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    entries.sort();
    assert!(
        entries.len() >= 30,
        "benchmark set has {} tasks",
        entries.len()
    );

    let mut used = vec![0usize; BUDGETS.len()];
    let mut dropped = vec![0usize; BUDGETS.len()];
    let mut raw_total = 0usize;
    for path in &entries {
        let task: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
        let id = task["id"].as_str().expect("id").to_string();
        let prompt = task["prompt"].as_str().unwrap_or_default().to_string();
        let dir = seed(&task, &id);
        let map = minds_code_intel::StructuralIndex::build(&dir).render_map(&[], 400);
        let map_items: Vec<String> = map
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect();
        let memory_items = vec![
            format!("- task kind: {}", task["kind"].as_str().unwrap_or("?")),
            format!("- prompt echo: {prompt}"),
        ];
        let candidates = map_items
            .iter()
            .chain(&memory_items)
            .map(String::as_str)
            .collect::<Vec<_>>();
        raw_total += estimate_tokens(&candidates.join("\n"));
        for (i, budget) in BUDGETS.iter().enumerate() {
            let out = compile(&CompileRequest {
                layers: vec![
                    Layer {
                        name: "repo-map".into(),
                        items: map_items.clone(),
                        max_tokens: Some(budget / 2),
                        module: None,
                    },
                    Layer {
                        name: "memory:project".into(),
                        items: memory_items.clone(),
                        max_tokens: Some(budget * 3 / 4),
                        module: None,
                    },
                ],
                budget: *budget,
                modules: None,
            });
            assert_eq!(out.ledger.used, estimate_tokens(&out.text), "{id}");
            assert!(
                out.ledger.used <= *budget,
                "{id}: used {} > budget {budget}",
                out.ledger.used
            );
            used[i] += out.ledger.used;
            dropped[i] += out.ledger.layers.iter().map(|l| l.dropped).sum::<usize>();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    let n = entries.len();
    println!(
        "offline context bench: {n} tasks, raw candidate tokens avg {}",
        raw_total / n
    );
    for (i, budget) in BUDGETS.iter().enumerate() {
        println!(
            "  budget {budget:>4}: avg used {:>4}, items dropped {:>3}, overrun 0/{n}",
            used[i] / n,
            dropped[i]
        );
    }
}
