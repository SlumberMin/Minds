//! Event pump with backpressure.
//!
//! The adapter produces domain events as fast as the runtime emits them; the
//! UI consumes batches at render speed. The pump sits between the two:
//!
//! - mergeable events (text deltas, tool output deltas) coalesce in place, so
//!   queue length is bounded by the number of distinct messages;
//! - non-mergeable events (`UiRequested`, `TurnYielded`, `SessionSettled`,
//!   `Stopped`) are never merged or dropped and keep their relative order;
//! - batches are acknowledged by the UI; when too many batches are in flight
//!   the interval widens instead of letting the queue grow;
//! - while the window is hidden nothing is sent, only coalesced.
//!
//! Merging must never reorder events: a delta only joins a contiguous run of
//! mergeable events at the tail of the queue. If a non-mergeable event sits in
//! between, the delta becomes a new entry (see implementation-notes §2).

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::domain::{MessagePatch, RuntimeEvent, ToolCallEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PumpConfig {
    /// Normal batching interval.
    pub initial_interval: Duration,
    /// Ceiling applied when the consumer falls behind.
    pub max_interval: Duration,
    /// Batches allowed in flight before the interval starts widening.
    pub max_unacked: u64,
}

impl Default for PumpConfig {
    fn default() -> Self {
        Self {
            initial_interval: Duration::from_millis(16),
            max_interval: Duration::from_millis(100),
            max_unacked: 2,
        }
    }
}

/// One delivered batch. `seq` starts at 1 and is what the UI acks.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventBatch {
    pub seq: u64,
    pub events: Vec<RuntimeEvent>,
}

#[derive(Debug)]
pub struct EventPump {
    config: PumpConfig,
    pending: Vec<RuntimeEvent>,
    interval: Duration,
    last_flush: Option<Instant>,
    paused: bool,
    sent_seq: u64,
    last_ack: u64,
}

impl EventPump {
    pub fn new() -> Self {
        Self::with_config(PumpConfig::default())
    }

    pub fn with_config(config: PumpConfig) -> Self {
        Self {
            config,
            pending: Vec::new(),
            interval: config.initial_interval,
            last_flush: None,
            paused: false,
            sent_seq: 0,
            last_ack: 0,
        }
    }

    /// Queue an event, coalescing it into the tail run when possible.
    pub fn push(&mut self, event: RuntimeEvent) {
        if let Some(tail) = self.pending.last_mut()
            && try_merge(tail, &event)
        {
            return;
        }
        self.pending.push(event);
    }

    /// Take a batch if the interval elapsed and the pump is not paused.
    pub fn flush(&mut self, now: Instant) -> Option<EventBatch> {
        if self.paused || self.pending.is_empty() {
            return None;
        }
        if let Some(last) = self.last_flush
            && now.saturating_duration_since(last) < self.interval
        {
            return None;
        }

        self.sent_seq += 1;
        self.last_flush = Some(now);
        let events = std::mem::take(&mut self.pending);
        if self.unacked() > self.config.max_unacked {
            self.interval = self
                .interval
                .saturating_add(self.interval / 2)
                .min(self.config.max_interval);
        }
        Some(EventBatch {
            seq: self.sent_seq,
            events,
        })
    }

    /// Acknowledge processed batches. Acks for unsent or already-acked batches
    /// are ignored, so a duplicate ack cannot corrupt the interval state.
    pub fn ack(&mut self, seq: u64) {
        if seq <= self.last_ack || seq > self.sent_seq {
            return;
        }
        self.last_ack = seq;
        if self.unacked() == 0 {
            self.interval = self.config.initial_interval;
        }
    }

    /// Window hidden: stop sending, keep coalescing.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Window shown: flush as soon as possible.
    pub fn resume(&mut self) {
        self.paused = false;
        self.last_flush = None;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    pub fn unacked(&self) -> u64 {
        self.sent_seq.saturating_sub(self.last_ack)
    }
}

impl Default for EventPump {
    fn default() -> Self {
        Self::new()
    }
}

/// Merge `incoming` into `tail` when both belong to the same mergeable run.
fn try_merge(tail: &mut RuntimeEvent, incoming: &RuntimeEvent) -> bool {
    match (&mut *tail, incoming) {
        (
            RuntimeEvent::MessageUpdated {
                message_id: left_id,
                role: left_role,
                patch: left_patch,
            },
            RuntimeEvent::MessageUpdated {
                message_id: right_id,
                role: right_role,
                patch: right_patch,
            },
        ) if left_id == right_id && left_role == right_role => {
            merge_patch(left_patch, right_patch);
            true
        }
        (
            RuntimeEvent::ToolCall {
                event:
                    ToolCallEvent {
                        call_id: left_id,
                        phase: crate::domain::ToolCallPhase::Updated,
                        output: left_output,
                        ..
                    },
            },
            RuntimeEvent::ToolCall {
                event:
                    ToolCallEvent {
                        call_id: right_id,
                        phase: crate::domain::ToolCallPhase::Updated,
                        output: right_output,
                        ..
                    },
            },
        ) if left_id == right_id && right_output.is_some() => {
            let appended = right_output.as_deref().unwrap_or_default();
            let target = left_output.get_or_insert_with(String::new);
            target.push_str(appended);
            true
        }
        _ => false,
    }
}

/// Patch merge rules: a replacement supersedes earlier text, an append adds
/// after it. Within one merged patch the consumer applies `replace_text` first,
/// then `append_text`.
fn merge_patch(left: &mut MessagePatch, right: &MessagePatch) {
    if let Some(replacement) = &right.replace_text {
        left.replace_text = Some(replacement.clone());
        left.append_text = None;
    }
    if let Some(appended) = &right.append_text {
        left.append_text = Some(left.append_text.take().unwrap_or_default() + appended);
    }
    if let Some(reasoning) = &right.append_reasoning {
        left.append_reasoning = Some(left.append_reasoning.take().unwrap_or_default() + reasoning);
    }
    if right.status.is_some() {
        left.status = right.status;
    }
}

#[cfg(test)]
mod tests {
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
}
