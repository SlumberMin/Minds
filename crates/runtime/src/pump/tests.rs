use super::*;
use crate::domain::{MessageRole, MessageStatus, ToolCallPhase, UiRequest};

fn text_delta(message_id: &str, text: &str) -> RuntimeEvent {
    RuntimeEvent::MessageUpdated {
        message_id: message_id.into(),
        role: MessageRole::Assistant,
        patch: MessagePatch {
            append_text: Some(text.into()),
            ..MessagePatch::default()
        },
    }
}

fn ui_request(request_id: &str) -> RuntimeEvent {
    RuntimeEvent::UiRequested {
        request: UiRequest::Confirm {
            request_id: request_id.into(),
            title: "Continue?".into(),
            message: None,
            timeout_ms: None,
        },
    }
}

fn tool_output(call_id: &str, text: &str) -> RuntimeEvent {
    RuntimeEvent::ToolCall {
        event: ToolCallEvent {
            call_id: call_id.into(),
            phase: ToolCallPhase::Updated,
            tool: "shell".into(),
            input: None,
            output: Some(text.into()),
            exit_code: None,
            error: None,
        },
    }
}

#[test]
fn coalesces_consecutive_text_deltas_for_the_same_message() {
    let mut pump = EventPump::new();
    pump.push(text_delta("m1", "Hel"));
    pump.push(text_delta("m1", "lo, "));
    pump.push(text_delta("m1", "world"));
    assert_eq!(pump.pending_len(), 1);

    let batch = pump
        .flush(Instant::now())
        .expect("first flush is immediate");
    assert_eq!(batch.seq, 1);
    assert_eq!(batch.events.len(), 1);
    assert!(matches!(
        &batch.events[0],
        RuntimeEvent::MessageUpdated { patch, .. }
            if patch.append_text.as_deref() == Some("Hello, world")
    ));
}

#[test]
fn never_merges_across_a_non_mergeable_event() {
    let mut pump = EventPump::new();
    pump.push(text_delta("m1", "a"));
    pump.push(ui_request("r1"));
    pump.push(text_delta("m1", "b"));

    let batch = pump.flush(Instant::now()).expect("flush");
    assert_eq!(batch.events.len(), 3);
    assert!(matches!(batch.events[1], RuntimeEvent::UiRequested { .. }));
}

#[test]
fn replacement_supersedes_earlier_text() {
    let mut pump = EventPump::new();
    pump.push(text_delta("m1", "draft"));
    pump.push(RuntimeEvent::MessageUpdated {
        message_id: "m1".into(),
        role: MessageRole::Assistant,
        patch: MessagePatch {
            replace_text: Some("final".into()),
            ..MessagePatch::default()
        },
    });
    pump.push(text_delta("m1", " text"));

    let batch = pump.flush(Instant::now()).expect("flush");
    let patch = match &batch.events[0] {
        RuntimeEvent::MessageUpdated { patch, .. } => patch,
        other => panic!("expected message update, got {other:?}"),
    };
    assert_eq!(patch.replace_text.as_deref(), Some("final"));
    assert_eq!(patch.append_text.as_deref(), Some(" text"));
}

#[test]
fn merges_tool_output_deltas_but_not_phase_changes() {
    let mut pump = EventPump::new();
    pump.push(tool_output("c1", "line 1\n"));
    pump.push(tool_output("c1", "line 2\n"));
    assert_eq!(pump.pending_len(), 1);

    pump.push(RuntimeEvent::ToolCall {
        event: ToolCallEvent {
            call_id: "c1".into(),
            phase: ToolCallPhase::Finished,
            tool: "shell".into(),
            input: None,
            output: None,
            exit_code: Some(0),
            error: None,
        },
    });
    assert_eq!(pump.pending_len(), 2);
}

#[test]
fn respects_the_batch_interval() {
    let mut pump = EventPump::new();
    let start = Instant::now();
    pump.push(text_delta("m1", "a"));

    let first = pump.flush(start).expect("first batch is immediate");
    assert_eq!(first.seq, 1);

    pump.push(text_delta("m1", "b"));
    assert!(pump.flush(start + Duration::from_millis(5)).is_none());
    assert!(pump.flush(start + Duration::from_millis(20)).is_some());
}

#[test]
fn widens_the_interval_when_the_consumer_stops_acking() {
    let mut pump = EventPump::new();
    let mut now = Instant::now();

    // Two batches in flight is the allowed maximum: cadence stays normal.
    for index in 0..2 {
        pump.push(text_delta("m1", &format!("delta-{index}")));
        now += pump.interval();
        assert!(pump.flush(now).is_some());
        assert_eq!(pump.interval(), Duration::from_millis(16), "not yet behind");
    }

    // A third unacked batch exceeds the allowance and widens the interval.
    pump.push(text_delta("m1", "delta-2"));
    now += pump.interval();
    assert!(pump.flush(now).is_some());
    assert_eq!(pump.unacked(), 3);
    assert_eq!(pump.interval(), Duration::from_millis(24));

    // Acking everything restores the normal cadence.
    pump.ack(3);
    assert_eq!(pump.unacked(), 0);
    assert_eq!(pump.interval(), Duration::from_millis(16));
}

#[test]
fn interval_is_clamped_to_the_configured_maximum() {
    let mut pump = EventPump::with_config(PumpConfig {
        initial_interval: Duration::from_millis(16),
        max_interval: Duration::from_millis(40),
        max_unacked: 0,
    });
    let mut now = Instant::now();
    for _ in 0..20 {
        pump.push(ui_request("r"));
        now += pump.interval();
        let _ = pump.flush(now);
    }
    assert_eq!(pump.interval(), Duration::from_millis(40));
}

#[test]
fn ignores_duplicate_and_future_acks() {
    let mut pump = EventPump::new();
    pump.push(ui_request("r"));
    let batch = pump.flush(Instant::now()).expect("flush");
    pump.ack(batch.seq + 10);
    assert!(pump.unacked() >= 1, "ack for an unsent batch is ignored");
    pump.ack(batch.seq);
    assert_eq!(pump.unacked(), 0);
    pump.ack(batch.seq);
    assert_eq!(pump.unacked(), 0);
}

#[test]
fn paused_pump_coalesces_without_sending() {
    let mut pump = EventPump::new();
    pump.pause();
    let start = Instant::now();
    pump.push(text_delta("m1", "a"));
    pump.push(text_delta("m1", "b"));
    assert!(pump.flush(start + Duration::from_secs(5)).is_none());
    assert_eq!(pump.pending_len(), 1);

    pump.resume();
    let batch = pump
        .flush(start + Duration::from_secs(5))
        .expect("resume flushes");
    assert_eq!(batch.events.len(), 1);
}

#[test]
fn status_updates_are_kept_from_the_last_patch() {
    let mut pump = EventPump::new();
    pump.push(RuntimeEvent::MessageUpdated {
        message_id: "m1".into(),
        role: MessageRole::Assistant,
        patch: MessagePatch {
            status: Some(MessageStatus::Streaming),
            ..MessagePatch::default()
        },
    });
    pump.push(RuntimeEvent::MessageUpdated {
        message_id: "m1".into(),
        role: MessageRole::Assistant,
        patch: MessagePatch {
            status: Some(MessageStatus::Complete),
            ..MessagePatch::default()
        },
    });

    let batch = pump.flush(Instant::now()).expect("flush");
    assert!(matches!(
        &batch.events[0],
        RuntimeEvent::MessageUpdated { patch, .. }
            if patch.status == Some(MessageStatus::Complete)
    ));
}
