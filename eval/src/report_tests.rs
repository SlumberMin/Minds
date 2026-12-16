use super::*;
use crate::{controls, experiment, metrics, task};
use minds_runtime::domain::{ThinkingLevel, UsageCost};
use serde_json::Value;

fn observed(answer: &str) -> Observed {
    Observed {
        model: Model {
            provider: "synthetic".into(),
            id: "test".into(),
            name: "offline".into(),
            thinking: Some(ThinkingLevel::Low),
            thinking_levels: vec![ThinkingLevel::Low],
        },
        answer: answer.into(),
        usage: None,
        session: live::Counts {
            user_messages: 1,
            assistant_messages: 1,
            tool_calls: 0,
            tool_results: 0,
        },
        stalls: 0,
    }
}

fn simulate(id: &str, mut reply: impl FnMut(&Path) -> Result<Observed>) -> Result<Run> {
    let task = task::fixtures()?.remove(id).unwrap();
    let policy = PolicyResolver::embedded();
    let expected = task.prepare(&policy)?;
    let mut run = collect(
        &[task],
        2,
        &policy,
        "19.6.0",
        Some("fixture-v1".into()),
        |root, prefix, message| {
            assert_eq!(prefix, policy.stable_prefix());
            assert_eq!(message, expected);
            reply(root)
        },
    )?;
    // Exercise comparisons even in source archives without Git metadata.
    run.build_sha = Some("a".repeat(40));
    run.build_dirty = Some(false);
    Ok(run)
}

#[test]
fn static_scoring_round_trips_and_records_only_observed_answers() {
    let control = controls::for_task("review-null").unwrap();
    let answer = control.correct.to_string();
    let run = simulate("review-null", |_| Ok(observed(&answer))).unwrap();
    let json = serde_json::to_value(&run).unwrap();
    assert_eq!(json["schema"], SCHEMA);
    assert_eq!(json["environment"]["proposal_execution"], false);
    assert_eq!(json["results"][0]["session"]["tool_calls"], 0);
    assert_eq!(json["results"][0]["criterion"], "location");
    assert_eq!(json["results"][0]["answer_sha256"], digest(&answer));
    assert!(!json.to_string().contains("src/get.ts"));
    assert_eq!(json["results"][0].get("usage"), Some(&Value::Null));
    let loaded: Run = serde_json::from_value(json.clone()).unwrap();
    let wrong = simulate("review-null", |_| Ok(observed(&control.wrong.to_string()))).unwrap();
    let compared = experiment::compare(&wrong, &loaded).unwrap();
    assert_eq!((compared.baseline, compared.candidate), (0.0, 1.0));
    assert_eq!(compared.interval, None);
    for (key, field) in [
        ("/environment", "proposal_execution"),
        ("/environment/model", "thinking"),
        ("/results/0", "session"),
        ("/results/0", "usage"),
        ("/results/0", "criterion"),
    ] {
        let mut invalid = json.clone();
        invalid
            .pointer_mut(key)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            serde_json::from_value::<Run>(invalid).is_err(),
            "{key} {field}"
        );
    }
}

#[test]
fn alternative_code_stays_unverified_and_prevents_aggregate_or_comparison() {
    let answer = r#"{"files":{"src/a.ts":"export function add(a:number,b:number){return a+b;}"}}"#;
    let candidate = simulate("debug-exit", |_| Ok(observed(answer))).unwrap();
    let known = controls::for_task("debug-exit")
        .unwrap()
        .correct
        .to_string();
    let base = simulate("debug-exit", |_| Ok(observed(&known))).unwrap();
    assert!(base.results.iter().all(TaskResult::passed));
    let summary = metrics::summarize(&candidate.results);
    assert_eq!(summary.unverified, 2);
    assert_eq!(summary.pass_rate, None);
    assert!(experiment::compare(&base, &candidate).is_err());
}

#[test]
fn rejects_partial_runs_model_changes_writes_and_invalid_usage() {
    let mut count = 0;
    assert!(
        simulate("ops-json", |_| {
            count += 1;
            ensure!(count < 2, "interrupted");
            Ok(observed("{}"))
        })
        .is_err()
    );
    assert_eq!(count, 2);
    let mut index = 0;
    assert!(
        simulate("ops-json", |_| {
            let mut o = observed("{}");
            index += 1;
            o.model.id = format!("changed-{index}");
            Ok(o)
        })
        .is_err()
    );
    assert!(
        simulate("ops-json", |root| {
            std::fs::write(root.join("config.json"), "{}")?;
            Ok(observed("{}"))
        })
        .is_err()
    );

    let mut usage = UsageReport {
        input_tokens: 10,
        output_tokens: 2,
        cache_read_tokens: Some(0),
        cache_write_tokens: 0,
        total_tokens: 12,
        cost: UsageCost {
            input: 0.1,
            output: 0.01,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.11,
        },
    };
    let with_usage = |u: &UsageReport| {
        simulate("ops-json", |_| {
            let mut o = observed("{}");
            o.usage = Some(u.clone());
            Ok(o)
        })
    };
    let base = with_usage(&usage).unwrap();
    assert_eq!(base.results[0].usage.as_ref(), Some(&usage));
    usage.cost.total = f64::NAN;
    assert!(with_usage(&usage).is_err());
    usage.cost.total = 0.11;
    usage.input_tokens = -1;
    assert!(with_usage(&usage).is_err());
    let mut changed = base.clone();
    changed.run_id = "0".repeat(32);
    changed.results[0].usage = Some(usage);
    assert!(experiment::compare(&base, &changed).is_err());
}
