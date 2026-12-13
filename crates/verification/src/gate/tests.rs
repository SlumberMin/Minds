use super::*;

fn spec(claims: Vec<ClaimKind>) -> ContractSpec {
    ContractSpec {
        claims,
        context: GateContext {
            claimed_at_unix: 1_000,
            target_files: vec![PathBuf::from("src/a.rs")],
        },
    }
}

fn exit(claim: ClaimKind, code: i32, at: i64) -> Evidence {
    Evidence {
        claim,
        source: EvidenceSource::ExitCode {
            command: "cargo test".into(),
            code,
        },
        at_unix: at,
        detail: String::new(),
    }
}

#[test]
fn exit_code_zero_satisfies() {
    let report = judge(
        &spec(vec![ClaimKind::TestsPass]),
        &[exit(ClaimKind::TestsPass, 0, 900)],
    );
    assert_eq!(report.overall, GateStatus::Satisfied);
}

#[test]
fn failing_exit_code_contradicts() {
    let report = judge(
        &spec(vec![ClaimKind::TestsPass]),
        &[exit(ClaimKind::TestsPass, 101, 900)],
    );
    assert_eq!(report.overall, GateStatus::Contradicted);
}

#[test]
fn no_evidence_is_missing_not_satisfied() {
    let report = judge(&spec(vec![ClaimKind::BuildOk]), &[]);
    assert_eq!(report.overall, GateStatus::Missing);
    assert_eq!(report.missing, vec![ClaimKind::BuildOk]);
}

#[test]
fn evidence_after_claim_is_stale() {
    let report = judge(
        &spec(vec![ClaimKind::TestsPass]),
        &[exit(ClaimKind::TestsPass, 0, 2_000)],
    );
    assert_eq!(report.overall, GateStatus::Stale);
}

#[test]
fn model_prose_is_not_evidence() {
    let report = judge(
        &spec(vec![ClaimKind::TestsPass]),
        &[Evidence {
            claim: ClaimKind::TestsPass,
            source: EvidenceSource::TraceSpan {
                span_id: "s1".into(),
            },
            at_unix: 900,
            detail: "测试已通过".into(),
        }],
    );
    assert_eq!(report.overall, GateStatus::Missing);
}

#[test]
fn diff_must_touch_target_files() {
    let ev = Evidence {
        claim: ClaimKind::FileChanged,
        source: EvidenceSource::GitDiff {
            files: vec![PathBuf::from("src/other.rs")],
        },
        at_unix: 900,
        detail: String::new(),
    };
    let report = judge(&spec(vec![ClaimKind::FileChanged]), &[ev]);
    assert_eq!(report.overall, GateStatus::Contradicted);
}

#[test]
fn claim_names_roundtrip() {
    for kind in [
        ClaimKind::TestsPass,
        ClaimKind::BuildOk,
        ClaimKind::LintClean,
        ClaimKind::FileChanged,
        ClaimKind::NoUnrelatedChange,
        ClaimKind::BehaviorReproduced,
    ] {
        assert_eq!(ClaimKind::from_name(kind.as_str()), Some(kind));
    }
}

#[test]
fn only_an_identified_check_can_back_the_matching_claim() {
    for claim in [
        ClaimKind::TestsPass,
        ClaimKind::BehaviorReproduced,
        ClaimKind::BuildOk,
    ] {
        for command in [
            "shell",
            "echo ok",
            "check",
            "contest",
            "script:check",
            "cargo test && echo ok",
        ] {
            let mut e = exit(claim, 0, 900);
            e.source = EvidenceSource::ExitCode {
                command: command.into(),
                code: 0,
            };
            assert_eq!(judge(&spec(vec![claim]), &[e]).overall, GateStatus::Missing);
        }
    }
    assert_eq!(judge(&spec(vec![]), &[]).overall, GateStatus::Missing);
    let claim = ClaimKind::BehaviorReproduced;
    assert_eq!(
        judge(&spec(vec![claim]), &[exit(claim, 0, 100)]).overall,
        GateStatus::Missing
    );
}

#[test]
fn latest_attempt_supersedes_only_its_own_preset() {
    let claim = ClaimKind::TestsPass;
    let spec = spec(vec![claim]);
    let pass = exit(claim, 0, 50);
    let fail = exit(claim, 1, 50);
    assert_eq!(
        judge(&spec, &[fail.clone(), pass.clone()]).overall,
        GateStatus::Satisfied
    );
    assert_eq!(
        judge(&spec, &[pass.clone(), fail.clone()]).overall,
        GateStatus::Contradicted
    );
    let mut other = fail.clone();
    other.source = EvidenceSource::ExitCode {
        command: "script:test".into(),
        code: 1,
    };
    assert_eq!(
        judge(&spec, &[other, fail, pass]).overall,
        GateStatus::Contradicted
    );
}

#[test]
fn unknown_or_inconsistent_exit_never_satisfies() {
    for (status, code) in [
        ("timed-out", None),
        ("not-started", Some(0)),
        ("failed", Some(0)),
        ("passed", None),
        ("passed", Some(1)),
    ] {
        let result = CheckResult {
            id: "script:test".into(),
            status: status.into(),
            exit_code: code,
            output: "passed".into(),
            duration_ms: 20,
        };
        let claim = ClaimKind::TestsPass;
        let evidence = Evidence::from_check(claim, &result, 900);
        assert_eq!(
            judge(&spec(vec![claim]), &[evidence]).overall,
            GateStatus::Missing
        );
    }
}

#[test]
fn scope_is_independent_even_for_a_known_empty_delta() {
    let claim = ClaimKind::NoUnrelatedChange;
    let mut spec = spec(vec![claim]);
    let delta = |paths: &[&str]| Evidence {
        claim,
        source: EvidenceSource::GitDiff {
            files: paths.iter().map(PathBuf::from).collect(),
        },
        at_unix: 900,
        detail: String::new(),
    };
    assert_eq!(judge(&spec, &[delta(&[])]).overall, GateStatus::Satisfied);
    assert_eq!(
        judge(&spec, &[delta(&["src/a.rs", "b"])]).overall,
        GateStatus::Contradicted
    );
    spec.context.target_files.clear();
    for files in [vec![], vec!["src/a.rs"]] {
        assert_eq!(judge(&spec, &[delta(&files)]).overall, GateStatus::Missing);
    }
}
