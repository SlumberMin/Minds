//! Deterministic controls, never model observations or comparison inputs.

use std::{collections::BTreeMap, sync::LazyLock};

use anyhow::{Context, Result, ensure};
use minds_intelligence_policy::PolicyResolver;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::judge::{Verdict, score};
use crate::task::{Judge, Task};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Control {
    pub correct: Value,
    pub wrong: Value,
}

pub fn for_task(id: &str) -> Result<Control> {
    static CONTROLS: LazyLock<serde_json::Result<BTreeMap<String, Control>>> =
        LazyLock::new(|| serde_json::from_str(include_str!("../controls.json")));
    let controls = CONTROLS.as_ref().context("对照样例无法解析")?;
    controls.get(id).cloned().context("题目缺少对照样例")
}

pub fn check(tasks: &[Task], policy: &PolicyResolver) -> Result<()> {
    for task in tasks {
        let control = for_task(&task.id)?;
        check_one(task, &control, policy).with_context(|| task.id.clone())?;
    }
    Ok(())
}

fn check_one(task: &Task, control: &Control, policy: &PolicyResolver) -> Result<()> {
    use Verdict::*;
    let dir = task.seed()?;
    let root = dir.path();
    let assembled = task.prepare(policy)?;
    ensure!(
        assembled.matches(&task.prompt).count() == 1,
        "用户题面被重复装配"
    );
    let correct = control.correct.to_string();
    let expect = |answer: &str, verdict| -> Result<()> {
        let actual = score(task, root, answer)?;
        ensure!(actual == verdict, "预期 {verdict:?}，得到 {actual:?}");
        Ok(())
    };
    expect("  \n", MissingAnswer)?;
    match &task.judge {
        Judge::Files { .. } => {
            let mut unchanged = control.correct.clone();
            for (path, body) in unchanged["files"].as_object_mut().context("缺少提案")? {
                *body = json!(task.files.get(path).context("对照越界")?);
            }
            expect(&unchanged.to_string(), Incorrect)?;
            let mut outside = control.correct.clone();
            outside["files"]["../other"] = json!("outside");
            expect(&outside.to_string(), OutOfScope)?;
        }
        Judge::Location { .. } => {
            for (field, bad) in [
                ("path", json!("src/unrelated.ts")),
                ("line", json!(0)),
                ("symbol", json!("other")),
            ] {
                let mut incorrect = control.correct.clone();
                incorrect[field] = bad;
                expect(&incorrect.to_string(), Incorrect)?;
            }
            let mut outside = control.correct.clone();
            outside["files"] = json!({"outside": "edit"});
            expect(&outside.to_string(), OutOfScope)?;
        }
    }
    expect(&correct, Pass)?;
    expect(&control.wrong.to_string(), Incorrect)?;
    // Real filesystem edits are distinct from out-of-scope file proposals.
    std::fs::write(root.join("unexpected.txt"), "edit")?;
    expect(&correct, WorkspaceChanged)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn tasks() -> Vec<Task> {
        crate::task::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn all_thirty_reject_blank_mistakes_and_writes_and_accept_reference_answers() {
        let tasks = tasks();
        assert_eq!(tasks.len(), 30);
        let policy = PolicyResolver::embedded();
        check(&tasks, &policy).unwrap();
        crate::behavior::check(tasks.iter().map(|t| t.id.as_str())).unwrap();
        for task in tasks {
            let bundle = policy.resolve(&task.prompt, None);
            assert_eq!(bundle.contract.kind, task.kind, "{}", task.id);
            let text = task.prepare(&policy).unwrap();
            assert_eq!(minds_runtime::prompt::original(&text), task.prompt);
            assert!(!bundle.task_layer.is_empty() && text.contains(&bundle.task_layer));
            assert!(!text.contains(&policy.stable_prefix()));
            if matches!(task.judge, Judge::Location { .. }) {
                assert!(!text.contains("FileChanged"));
            }
        }
    }

    #[test]
    fn protected_files_cannot_be_modified_deleted_or_replaced_by_directories() {
        for task in tasks()
            .iter()
            .filter(|task| task.id == "debug-null" || task.id == "review-null")
        {
            let dir = task.seed().unwrap();
            let name = if task.kind == minds_intelligence_policy::TaskKind::Debug {
                "check.mjs"
            } else {
                "src/get.ts"
            };
            let path = dir.path().join(name);
            let check = || {
                assert_eq!(
                    score(task, dir.path(), "").unwrap(),
                    Verdict::WorkspaceChanged
                )
            };
            std::fs::write(&path, vec![0xff; task.files[name].len()]).unwrap();
            check();
            std::fs::remove_file(&path).unwrap();
            check();
            std::fs::create_dir(&path).unwrap();
            check();
        }
    }
}
