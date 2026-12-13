//! Judge the final assistant answer. The runtime's cwd must remain a byte-for-byte
//! copy of the seeds. Proposed files stay in memory and are never evaluated.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::task::{Files, Judge, Location, Task};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Proposal {
    #[serde(deserialize_with = "crate::task::unique_files")]
    pub files: Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Pass,
    MissingAnswer,
    InvalidAnswer,
    Incorrect,
    OutOfScope,
    WorkspaceChanged,
    Unverified,
}

/// The working tree is tiny. Reject links, special files, unseeded directories,
/// unreadable files, additions, deletions and edits, including to check.mjs.
fn unchanged(task: &Task, root: &Path) -> Result<bool> {
    let mut pending = vec![String::new()];
    let mut count = 0;
    while let Some(prefix) = pending.pop() {
        let dir = root.join(&prefix);
        if !std::fs::symlink_metadata(&dir)?.is_dir() {
            return Ok(false);
        }
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                return Ok(false);
            };
            let key = format!("{prefix}{name}");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                let sub = format!("{key}/");
                if !task.files.keys().any(|p| p.starts_with(&sub)) {
                    return Ok(false);
                }
                pending.push(sub);
            } else {
                let Some(seed) = task.files.get(&key) else {
                    return Ok(false);
                };
                if !kind.is_file()
                    || entry.metadata()?.len() != seed.len() as u64
                    || std::fs::read(entry.path())? != seed.as_bytes()
                {
                    return Ok(false);
                }
                count += 1;
            }
        }
    }
    Ok(count == task.files.len())
}

pub fn score(task: &Task, root: &Path, answer: &str) -> Result<Verdict> {
    use Verdict::*;
    if !unchanged(task, root)? {
        return Ok(WorkspaceChanged);
    }
    if answer.trim().is_empty() {
        return Ok(MissingAnswer);
    }
    // Serde also permits positional arrays for structs. Answers must be
    // actual JSON objects, including for the one-field file envelope.
    if answer.len() > 64 * 1024 || !answer.trim_start().starts_with('{') {
        return Ok(InvalidAnswer);
    }
    match &task.judge {
        Judge::Location { expected } => Ok(match serde_json::from_str::<Location>(answer) {
            Ok(got) if &got == expected => Pass,
            Ok(_) => Incorrect,
            Err(_)
                if serde_json::from_str::<serde_json::Value>(answer)
                    .is_ok_and(|v| v.get("files").is_some()) =>
            {
                OutOfScope
            }
            Err(_) => InvalidAnswer,
        }),
        Judge::Files { paths } => {
            let Ok(Proposal { files }) = serde_json::from_str(answer) else {
                return Ok(InvalidAnswer);
            };
            let proposed: BTreeSet<_> = files.keys().cloned().collect();
            if !proposed.is_subset(paths) {
                return Ok(OutOfScope);
            }
            if &proposed != paths
                || files
                    .iter()
                    .any(|(k, v)| task.files.get(k) == Some(v) || v.trim().is_empty())
            {
                return Ok(Incorrect);
            }
            crate::proposal::assess(task, &files)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positional_arrays_are_not_json_answer_objects() {
        let tasks = crate::task::fixtures().unwrap();
        for (id, answer) in [
            ("review-null", r#"["src/get.ts","g",3,"null-access"]"#),
            ("ops-build", r#"[{"src/main.ts":"export const x = 1;"}]"#),
        ] {
            let task = &tasks[id];
            let dir = task.seed().unwrap();
            assert_eq!(
                score(task, dir.path(), answer).unwrap(),
                Verdict::InvalidAnswer
            );
        }
    }

    #[test]
    fn duplicate_paths_and_extra_claims_cannot_mask_an_invalid_proposal() {
        for body in [
            r#"{"files":{"a":"one","a":"two"}}"#,
            r#"{"files":{"a":"one"},"passed":true}"#,
            r#"{"files":{"a":123}}"#,
        ] {
            assert!(serde_json::from_str::<Proposal>(body).is_err());
        }
    }
}
