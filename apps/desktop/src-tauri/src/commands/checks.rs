//! Project preset checks (issue #10) — thin Tauri layer over
//! `minds-verification::checks` (Q4: logic sunk to a crate, commands stay
//! here). The renderer names a workspace and a check id, never a command
//! line: the host derives the command from files inside the workspace root,
//! so a renderer bug cannot run an arbitrary program.

use std::path::Path;
use std::time::Duration;

use minds_verification::workspace::WorkspaceVersion;
use minds_workspace::WorkspaceRegistry;
use tauri::State;

use crate::evidence_observer::CheckTicket;
pub use minds_verification::checks::{CheckPreset, CheckResult};

const TIMEOUT: Duration = Duration::from_secs(600);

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
    Ok(minds_verification::checks::presets_for(&root_of(
        &registry,
        &workspace_id,
    )?))
}

/// Render the workspace repo map (Phase 3) within a token budget.
#[tauri::command]
pub async fn get_repo_map(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: String,
    focus: Vec<String>,
    token_budget: Option<usize>,
) -> Result<String, String> {
    let root = root_of(&registry, &workspace_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let index = minds_code_intel::StructuralIndex::build(&root);
        let focus: Vec<std::path::PathBuf> = focus.iter().map(std::path::PathBuf::from).collect();
        index.render_map(&focus, token_budget.unwrap_or(1000).clamp(100, 8000))
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn run_project_check(
    registry: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    policies: State<'_, crate::policy_registry::PolicyRegistry>,
    workspace_id: String,
    check_id: String,
) -> Result<CheckResult, String> {
    let root = root_of(&registry, &workspace_id)?;
    // A workspace check has no session id in the UI. Bind it before dispatch
    // only when exactly one live turn owns this workspace. Never broadcast.
    let ticket = policies
        .observer_for(&root)
        .and_then(|o| o.begin_check(&root, &check_id));
    tauri::async_runtime::spawn_blocking(move || run_with_evidence(&root, &check_id, ticket))
        .await
        .map_err(|error| error.to_string())?
}

fn run_with_evidence(
    root: &Path,
    id: &str,
    ticket: Option<CheckTicket>,
) -> Result<CheckResult, String> {
    let before = ticket
        .as_ref()
        .filter(|_| minds_verification::receipts::recognized(root, id))
        .and_then(|_| WorkspaceVersion::capture(root));
    let result = minds_verification::checks::run_by_id(root, id, TIMEOUT)?;
    if let Some(ticket) = ticket {
        // A check that rewrites the very files it verified is inconclusive.
        let stable = before.filter(|v| WorkspaceVersion::capture(root).as_ref() == Some(v));
        ticket.record_check(&result, stable);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence_observer::EvidenceObserver;
    use minds_runtime::domain::{Notice, RuntimeEvent, ToolCallEvent, ToolCallPhase, TurnStatus};
    use std::path::PathBuf;
    use std::process::Command;

    struct Repo(PathBuf);
    impl Repo {
        fn new(git: bool) -> Self {
            let path = std::env::temp_dir().join(format!("minds-check-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            if git {
                assert!(
                    Command::new("git")
                        .current_dir(&path)
                        .args(["init", "-q"])
                        .status()
                        .unwrap()
                        .success()
                );
            }
            Self(path.canonicalize().unwrap())
        }
        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }
        fn observer(&self) -> EvidenceObserver {
            EvidenceObserver::new(Some(self.0.clone()))
        }
        fn ticket(&self, o: &EvidenceObserver) -> CheckTicket {
            o.begin_check(&self.0, "script:test").unwrap()
        }
    }
    impl Drop for Repo {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn start(o: &EvidenceObserver, id: &str, claims: &[&str], targets: &[&str]) {
        o.set_claims_with_targets(
            claims.iter().map(|s| s.to_string()).collect(),
            targets.iter().map(PathBuf::from).collect(),
        );
        o.observe(&RuntimeEvent::TurnStarted { turn_id: id.into() });
    }

    fn finish(o: &EvidenceObserver, id: &str, status: TurnStatus) -> Option<Notice> {
        o.observe(&RuntimeEvent::TurnYielded {
            turn_id: id.into(),
            status,
            usage: None,
        })
    }

    #[test]
    fn old_dirty_file_and_echo_do_not_certify_a_turn() {
        let repo = Repo::new(true);
        repo.write("old", "one");
        let o = repo.observer();
        start(
            &o,
            "a",
            &[
                "TestsPass",
                "FileChanged",
                "NoUnrelatedChange",
                "BehaviorReproduced",
            ],
            &[],
        );
        o.observe(&RuntimeEvent::ToolCall {
            event: ToolCallEvent {
                call_id: "call".into(),
                tool: "shell".into(),
                phase: ToolCallPhase::Finished,
                input: Some(serde_json::json!({"command":"echo ok"})),
                output: Some("ok".into()),
                exit_code: Some(0),
                error: None,
            },
        });
        let message = finish(&o, "a", TurnStatus::Completed).unwrap().message;
        for gap in [
            "missing",
            "tests-pass",
            "file-changed",
            "no-unrelated-change",
            "behavior-reproduced",
        ] {
            assert!(message.contains(gap), "{message}");
        }
        assert!(finish(&o, "a", TurnStatus::Completed).is_none());
    }

    #[test]
    fn delta_tracks_content_even_when_git_flags_dont_change() {
        let repo = Repo::new(true);
        repo.write("file", "one");
        repo.write("old", "old");
        assert!(
            Command::new("git")
                .current_dir(&repo.0)
                .args(["add", "file"])
                .status()
                .unwrap()
                .success()
        );
        repo.write("file", "abc");
        let o = repo.observer();
        let claims = ["FileChanged", "NoUnrelatedChange"];
        start(&o, "a", &claims, &["file"]);
        repo.write("file", "two");
        assert!(finish(&o, "a", TurnStatus::Completed).is_none());
        let rows = o.last_report();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "file-changed");
        assert_eq!(rows[1].0, "no-unrelated-change");
        assert!(rows.iter().all(|(_, status, detail)| status == "satisfied"
            && detail.contains("1 个文件")
            && !detail.contains("file")));
        o.set_claims(vec!["TestsPass".into()]);
        assert!(o.last_report().is_empty());
        assert!(finish(&o, "a", TurnStatus::Completed).is_none());
        assert!(o.last_report().is_empty());
        start(&o, "b", &claims, &["file"]);
        repo.write("file", "new");
        repo.write("old", "bad");
        let message = finish(&o, "b", TurnStatus::Completed).unwrap().message;
        assert!(message.contains("contradicted") && message.contains("no-unrelated-change"));
        assert!(!message.contains("file-changed"));
        assert_eq!(o.last_report()[1].1, "contradicted");
        start(&o, "c", &claims, &[]);
        repo.write("file", "abc");
        let gap = finish(&o, "c", TurnStatus::Completed).unwrap().message;
        assert!(gap.contains("no-unrelated-change") && !gap.contains("file-changed"));
    }

    #[test]
    fn real_project_check_retry_replaces_failure_then_edit_invalidates_it() {
        let repo = Repo::new(true);
        repo.write(
            "package.json",
            r#"{"scripts":{"test":"bun test ./case.test.ts"}}"#,
        );
        repo.write("bun.lock", "");
        repo.write(
            "case.test.ts",
            "import {test,expect} from 'bun:test'; import {value} from './value'; test('case',()=>expect(value).toBe(2));",
        );
        repo.write("value.ts", "export const value = 1;");
        let o = repo.observer();
        let run = || run_with_evidence(&repo.0, "script:test", Some(repo.ticket(&o))).unwrap();
        start(&o, "first", &["TestsPass"], &[]);
        assert_eq!(run().status, "failed");
        assert!(
            finish(&o, "first", TurnStatus::Completed)
                .unwrap()
                .message
                .contains("contradicted")
        );
        start(&o, "retry", &["TestsPass", "BehaviorReproduced"], &[]);
        assert_eq!(run().status, "failed");
        repo.write("value.ts", "export const value = 2;");
        let pass = run();
        assert_eq!(pass.status, "passed", "{}", pass.output);
        assert!(finish(&o, "retry", TurnStatus::Completed).is_none());
        let rows = o.last_report();
        assert_eq!(
            rows[0],
            (
                "tests-pass".into(),
                "satisfied".into(),
                "script:test 退出码 0".into()
            )
        );
        assert_eq!(rows[1].0, "behavior-reproduced");
        assert_eq!(rows[1].1, "satisfied");
        assert!(rows[1].2.contains("script:test"));
        start(&o, "third", &["TestsPass"], &[]);
        assert_eq!(run().status, "passed");
        repo.write("value.ts", "export const value = 3;");
        assert!(
            finish(&o, "third", TurnStatus::Completed)
                .unwrap()
                .message
                .contains("stale")
        );
        let rows = o.last_report();
        assert_eq!(rows[0].1, "missing");
        assert!(rows[0].2.contains("版本") && rows[0].2.contains("script:test"));
    }

    #[test]
    fn no_git_and_unknown_claims_stay_unverified() {
        let repo = Repo::new(false);
        let o = repo.observer();
        o.set_claims(vec!["UnknownClaim".into(), "FileChanged".into()]);
        o.observe(&RuntimeEvent::TurnStarted {
            turn_id: "test".into(),
        });
        repo.write("file", "new");
        let n = finish(&o, "test", TurnStatus::Completed).unwrap();
        assert!(n.message.contains("missing") && n.message.contains("file-changed"));
        start(&o, "read", &[], &[]);
        assert!(finish(&o, "read", TurnStatus::Completed).is_none());
    }

    #[test]
    fn late_receipts_and_ambiguous_sessions_cannot_cross_turns() {
        let repo = Repo::new(true);
        let (o, other) = (repo.observer(), repo.observer());
        start(&o, "old", &["TestsPass"], &[]);
        let old = repo.ticket(&o);
        assert!(finish(&o, "old", TurnStatus::Aborted).is_none());
        assert!(o.last_report().is_empty());
        start(&o, "new", &["TestsPass"], &[]);
        start(&other, "new", &["TestsPass"], &[]);
        let registry = crate::policy_registry::PolicyRegistry::default();
        registry.insert("a", Default::default(), o.clone());
        assert!(registry.observer_for(&repo.0).is_some());
        registry.insert("b", Default::default(), other.clone());
        assert!(registry.observer_for(&repo.0).is_none());
        let _current = repo.ticket(&o);
        old.record_check(
            &CheckResult {
                id: "script:test".into(),
                status: "passed".into(),
                exit_code: Some(0),
                duration_ms: 1,
                output: String::new(),
            },
            WorkspaceVersion::capture(&repo.0),
        );
        assert!(finish(&o, "old", TurnStatus::Completed).is_none());
        assert!(
            finish(&o, "new", TurnStatus::Completed)
                .unwrap()
                .message
                .contains("missing")
        );
        assert!(finish(&other, "new", TurnStatus::Failed).is_none());
    }

    // Local probe for the observer part of the batch sink, excluding the
    // renderer and transport. Keep wall-clock measurements out of routine CI.
    #[test]
    #[ignore = "manual latency probe with 1000 dirty files"]
    fn measure_yield_latency() {
        use crate::trace_observer::{TraceObserver, flush_pending};
        use std::time::Instant;

        let repo = Repo::new(true);
        let db = Repo::new(false);
        for i in 0..1000 {
            repo.write(&format!("file-{i}.txt"), "existing content");
        }
        let evidence = repo.observer();
        let trace = TraceObserver::new("latency".into(), db.0.join("traces.db"));
        let mut trace_us = Vec::new();
        let mut total_us = Vec::new();
        for i in 0..20 {
            let id = format!("turn-{i}");
            start(
                &evidence,
                &id,
                &["FileChanged", "NoUnrelatedChange"],
                &["file-0.txt"],
            );
            trace.observe(&RuntimeEvent::TurnStarted {
                turn_id: id.clone(),
            });
            repo.write("file-0.txt", &id);
            let event = RuntimeEvent::TurnYielded {
                turn_id: id,
                status: TurnStatus::Completed,
                usage: None,
            };
            let begin = Instant::now();
            trace.observe(&event);
            trace_us.push(begin.elapsed().as_micros());
            assert!(evidence.observe(&event).is_none());
            total_us.push(begin.elapsed().as_micros());
        }
        flush_pending().unwrap();
        for (name, mut times) in [("trace", trace_us), ("both", total_us)] {
            times.sort_unstable();
            eprintln!(
                "{name} (20 turns): p50={} us p95={} us",
                times[9], times[18]
            );
        }
    }
}
