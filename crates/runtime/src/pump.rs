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
mod tests;
