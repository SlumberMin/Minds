use super::super::record::RETAINED_BATCHES;
use super::*;

fn numbered(seq: u64, events: Vec<RuntimeEvent>) -> EventBatch {
    EventBatch { seq, events }
}

#[test]
fn a_record_keeps_the_binding_model_and_cursor() {
    let mut record = SessionRecord::new("omp".into());
    record.observe(&numbered(
        1,
        vec![RuntimeEvent::Bound {
            session: minds_runtime::domain::SessionRef {
                session_id: "s1".into(),
                cwd: Some("/repo".into()),
                title: Some("任务".into()),
            },
        }],
    ));
    record.observe(&numbered(
        2,
        vec![RuntimeEvent::ModelChanged {
            provider: "provider".into(),
            model_id: "model".into(),
            model_name: "Model".into(),
            thinking_level: Some(ThinkingLevel::High),
            thinking_levels: vec![ThinkingLevel::Auto, ThinkingLevel::High],
        }],
    ));

    let snapshot = record.snapshot("s1");
    assert_eq!(snapshot.status, SessionStatus::Ready);
    assert_eq!(snapshot.runtime_id, "omp");
    assert_eq!(snapshot.cursor, 2);
    assert_eq!(snapshot.retained_from, 1);
    assert_eq!(snapshot.cwd.as_deref(), Some("/repo"));
    assert_eq!(snapshot.title.as_deref(), Some("任务"));
    assert_eq!(
        snapshot.model.as_ref().map(|model| model.model_id.as_str()),
        Some("model")
    );
}

#[test]
fn a_record_replays_only_what_came_after_the_cursor() {
    let mut record = SessionRecord::new("omp".into());
    for seq in 1..=3 {
        record.observe(&numbered(seq, vec![RuntimeEvent::SessionSettled]));
    }

    let replay = record.replay(1);
    assert!(replay.complete, "nothing between 1 and the log was evicted");
    assert_eq!(
        replay
            .batches
            .iter()
            .map(|batch| batch.seq)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(replay.cursor, 3);
    assert!(
        record.replay(3).batches.is_empty(),
        "nothing after the head"
    );
}

#[test]
fn a_record_reports_a_gap_once_old_batches_are_evicted() {
    let mut record = SessionRecord::new("omp".into());
    for seq in 1..=(RETAINED_BATCHES as u64 + 2) {
        record.observe(&numbered(seq, vec![RuntimeEvent::SessionSettled]));
    }

    let replay = record.replay(0);
    assert!(!replay.complete, "the first batches are gone");
    assert_eq!(replay.batches.len(), RETAINED_BATCHES);
    assert_eq!(replay.batches.first().map(|batch| batch.seq), Some(3));
    assert!(record.replay(2).complete, "the log still covers 3 onwards");
}

#[test]
fn a_record_ignores_unnumbered_host_notices() {
    let mut record = SessionRecord::new("omp".into());
    record.observe(&numbered(
        0,
        vec![RuntimeEvent::Notice {
            notice: minds_runtime::domain::Notice {
                level: minds_runtime::domain::NoticeLevel::Warning,
                message: "restarting".into(),
                code: Some("runtime.restart".into()),
            },
        }],
    ));
    record.observe(&numbered(1, vec![RuntimeEvent::SessionSettled]));

    assert_eq!(record.snapshot("s1").retained_from, 1);
    assert_eq!(
        record.snapshot("s1").cursor,
        1,
        "an unnumbered batch is not a cursor"
    );
    assert!(record.replay(0).batches.iter().all(|batch| batch.seq > 0));
}

#[test]
fn a_record_marks_a_session_failed_when_the_supervisor_gives_up() {
    let mut record = SessionRecord::new("omp".into());
    record.observe(&numbered(
        1,
        vec![RuntimeEvent::Notice {
            notice: minds_runtime::domain::Notice {
                level: minds_runtime::domain::NoticeLevel::Error,
                message: "gave up".into(),
                code: Some("runtime.restart-failed".into()),
            },
        }],
    ));
    assert_eq!(record.snapshot("s1").status, SessionStatus::Failed);
}
