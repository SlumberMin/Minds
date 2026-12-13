//! A receipt is valid only in the check log that issued it. Each session
//! turn owns one log. Out-of-order completions cannot replace a newer run.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use crate::checks::CheckResult;
use crate::gate::{ClaimKind, Evidence, EvidenceSource};
use crate::workspace::WorkspaceVersion;

#[derive(Default)]
pub struct CheckLog(BTreeMap<String, Attempt>);

pub struct Ticket {
    id: String,
    token: Arc<()>,
}

struct Attempt {
    token: Arc<()>,
    version: Option<WorkspaceVersion>,
    evidence: Evidence,
    // Retain only a prior verified failure of the same test preset.
    failed: Option<(WorkspaceVersion, i32)>,
}

impl CheckLog {
    pub fn begin(&mut self, id: &str, claims: &[ClaimKind], at: i64) -> Option<Ticket> {
        let claim = ClaimKind::for_check(id)?;
        let reproduction =
            claim == ClaimKind::TestsPass && claims.contains(&ClaimKind::BehaviorReproduced);
        if !claims.contains(&claim) && !reproduction {
            return None;
        }
        let failed = self.0.remove(id).and_then(|prev| {
            if !reproduction {
                return None;
            }
            match (prev.version, prev.evidence.source) {
                (Some(v), EvidenceSource::ExitCode { code, .. }) if code != 0 => Some((v, code)),
                _ => prev.failed,
            }
        });
        let token = Arc::new(());
        self.0.insert(
            id.to_owned(),
            Attempt {
                token: token.clone(),
                version: None,
                evidence: Evidence {
                    claim,
                    source: EvidenceSource::Unavailable,
                    at_unix: at,
                    detail: id.into(),
                },
                failed,
            },
        );
        Some(Ticket {
            id: id.to_owned(),
            token,
        })
    }

    pub fn record(
        &mut self,
        ticket: Ticket,
        result: &CheckResult,
        version: Option<WorkspaceVersion>,
        at: i64,
    ) {
        if let Some(attempt) = self.0.get_mut(&ticket.id)
            && result.id == ticket.id
            && Arc::ptr_eq(&ticket.token, &attempt.token)
        {
            attempt.evidence = Evidence::from_check(attempt.evidence.claim, result, at);
            attempt.evidence.detail = ticket.id;
            attempt.version = version;
        }
    }

    pub fn needs_version(&self) -> bool {
        self.0.values().any(|check| check.version.is_some())
    }

    pub fn into_evidence(self, end: Option<&WorkspaceVersion>) -> Vec<Evidence> {
        let mut evidence = Vec::new();
        for (id, mut check) in self.0 {
            match (check.version.as_ref(), end) {
                (Some(a), Some(b)) if a != b => check.evidence.source = EvidenceSource::StaleCheck,
                (Some(_), Some(b)) => {
                    if let Some((failed, before)) = check.failed
                        && check.evidence.proves()
                        && let Some(paths) = failed.delta(b)
                        && !paths.is_empty()
                        && same_command(&id, &paths)
                    {
                        evidence.push(Evidence {
                            claim: ClaimKind::BehaviorReproduced,
                            source: EvidenceSource::Reproduction {
                                command: id.clone(),
                                before,
                                after: 0,
                            },
                            at_unix: check.evidence.at_unix,
                            detail: id,
                        });
                    }
                }
                _ => check.evidence.source = EvidenceSource::Unavailable,
            }
            evidence.push(check.evidence);
        }
        evidence
    }
}

fn same_command(id: &str, changed: &[std::path::PathBuf]) -> bool {
    match id {
        "cargo:test" => !changed.iter().any(|p| p == Path::new("Cargo.toml")),
        "script:test" => !changed.iter().any(|p| {
            ["package.json", "bun.lock", "bun.lockb"]
                .iter()
                .any(|name| p == Path::new(name))
        }),
        _ => false,
    }
}

/// Eligibility for evidence is narrower than eligibility to run a declared
/// script. Unknown wrappers still run when requested, but their exit status
/// cannot prove that a suite, linter or compiler actually ran.
pub fn recognized(root: &Path, id: &str) -> bool {
    if matches!(id, "cargo:test" | "cargo:build") {
        return root.join("Cargo.toml").is_file();
    }
    let Some(name) = id.strip_prefix("script:") else {
        return false;
    };
    let Some(manifest) = std::fs::read(root.join("package.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok())
    else {
        return false;
    };
    let Some(script) = manifest
        .get("scripts")
        .and_then(|s| s.get(name))
        .and_then(|s| s.as_str())
    else {
        return false;
    };
    recognized_script(name, script)
}

fn recognized_script(name: &str, script: &str) -> bool {
    if script.contains(['\r', '\n', '|', '&', ';', '>', '<', '$', '\x60', '(', ')']) {
        return false;
    }
    let words: Vec<_> = script.split_ascii_whitespace().collect();
    if words.iter().any(|arg| {
        matches!(
            *arg,
            "--version"
                | "-v"
                | "-V"
                | "-h"
                | "--help"
                | "--list"
                | "--listTests"
                | "--passWithNoTests"
                | "--pass-with-no-tests"
                | "--dry-run"
                | "--no-run"
        )
    }) {
        return false;
    }
    match name {
        "test" => matches!(
            words.as_slice(),
            ["bun" | "cargo", "test", ..]
                | ["vitest", "run", ..]
                | ["node", "--test", ..]
                | ["jest" | "mocha", ..]
        ),
        "lint" => matches!(
            words.as_slice(),
            ["biome", "check" | "lint", ..] | ["eslint", ..]
        ),
        "build" => matches!(
            words.as_slice(),
            ["vite" | "next" | "cargo", "build", ..] | ["tsc", "-b" | "--build", ..]
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_labels_do_not_turn_unrelated_commands_into_evidence() {
        for cmd in [
            "echo ok",
            "echo bun test",
            "vitest run || exit 0",
            "cargo test --no-run",
            "bun test --help",
            "jest --listTests",
        ] {
            assert!(!recognized_script("test", cmd), "{cmd}");
        }
        assert!(recognized_script("test", "bun test ./test.ts"));
        assert!(recognized_script("lint", "biome check ."));
        assert!(recognized_script("build", "vite build"));
        assert!(!recognized_script("check", "vite build"));
    }

    #[test]
    fn reproduction_requires_distinct_versions_and_the_same_command() {
        let dir = std::env::temp_dir().join(format!(
            "minds-receipts-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir(&dir).unwrap();
        assert!(
            std::process::Command::new("git")
                .current_dir(&dir)
                .args(["init", "-q"])
                .status()
                .unwrap()
                .success()
        );
        let mut log = CheckLog::default();
        let run = |log: &mut CheckLog, status: &str, code: i32| {
            let ticket = log
                .begin("script:test", &[ClaimKind::BehaviorReproduced], 1)
                .unwrap();
            let result = CheckResult {
                id: "script:test".into(),
                status: status.into(),
                exit_code: Some(code),
                output: String::new(),
                duration_ms: 10,
            };
            let v = WorkspaceVersion::capture(&dir).unwrap();
            log.record(ticket, &result, Some(v), 2);
        };
        let missing = |log: CheckLog| {
            let end = WorkspaceVersion::capture(&dir).unwrap();
            assert!(
                !log.into_evidence(Some(&end))
                    .iter()
                    .any(|e| e.claim == ClaimKind::BehaviorReproduced)
            );
        };
        run(&mut log, "failed", 1);
        run(&mut log, "passed", 0);
        missing(log);
        let mut log = CheckLog::default();
        run(&mut log, "failed", 1);
        std::fs::write(dir.join("package.json"), "{}").unwrap();
        run(&mut log, "passed", 0);
        missing(log);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
