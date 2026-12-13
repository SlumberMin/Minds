use super::*;

/// How many delivered batches a session keeps for replay.
///
/// A late listener only needs what it missed, and a bound keeps a long session
/// from growing without limit. 256 batches is far more than the gap a reconnect
/// or a slow listener can open.
pub(super) const RETAINED_BATCHES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionStatus {
    /// Opened, but the runtime has not reported a binding yet.
    Starting,
    Ready,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionModel {
    pub provider: String,
    pub model_id: String,
    pub model_name: String,
    /// How hard the model thinks right now; `None` when the runtime reports no
    /// selector at all.
    pub thinking_level: Option<ThinkingLevel>,
    /// Every selector the active model accepts, in the runtime's order.
    pub thinking_levels: Vec<ThinkingLevel>,
}

/// What the host knows about a live session without asking the runtime.
///
/// This is what makes a session that never delivered its binding diagnosable:
/// the renderer can ask what the host thinks instead of waiting on an event
/// that may already be gone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub session_id: String,
    pub runtime_id: String,
    pub status: SessionStatus,
    /// Absent for a runtime that does not use the host's approval modes.
    pub approval_mode: Option<minds_runtime::approval::PolicyMode>,
    /// Last batch sequence the host emitted for this session.
    pub cursor: u64,
    /// Oldest sequence still replayable.
    pub retained_from: u64,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub model: Option<SessionModel>,
}

/// Batches a session delivered after a sequence, plus whether the log still
/// covers everything in between.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReplay {
    pub batches: Vec<EventBatch>,
    pub complete: bool,
    pub cursor: u64,
}

/// What one session has delivered, kept so a late listener can catch up.
#[derive(Debug)]
pub(super) struct SessionRecord {
    runtime_id: String,
    status: SessionStatus,
    cursor: u64,
    log: std::collections::VecDeque<EventBatch>,
    cwd: Option<String>,
    title: Option<String>,
    model: Option<SessionModel>,
}

impl SessionRecord {
    pub(super) fn new(runtime_id: String) -> Self {
        Self {
            runtime_id,
            status: SessionStatus::Starting,
            cursor: 0,
            log: std::collections::VecDeque::new(),
            cwd: None,
            title: None,
            model: None,
        }
    }

    pub(super) fn observe(&mut self, batch: &EventBatch) {
        if batch.seq > self.cursor {
            self.cursor = batch.seq;
        }
        for event in &batch.events {
            self.observe_event(event);
        }
        self.log.push_back(batch.clone());
        while self.log.len() > RETAINED_BATCHES {
            self.log.pop_front();
        }
    }

    fn observe_event(&mut self, event: &RuntimeEvent) {
        match event {
            RuntimeEvent::Bound { session } => {
                self.status = SessionStatus::Ready;
                self.cwd = session.cwd.clone();
                self.title = session.title.clone();
            }
            RuntimeEvent::ModelChanged {
                provider,
                model_id,
                model_name,
                thinking_level,
                thinking_levels,
            } => {
                self.model = Some(SessionModel {
                    provider: provider.clone(),
                    model_id: model_id.clone(),
                    model_name: model_name.clone(),
                    thinking_level: *thinking_level,
                    thinking_levels: thinking_levels.clone(),
                });
            }
            RuntimeEvent::Stopped { .. } => self.status = SessionStatus::Stopped,
            // The supervisor gives up with this notice; the session is over.
            RuntimeEvent::Notice { notice }
                if notice.code.as_deref() == Some("runtime.restart-failed") =>
            {
                self.status = SessionStatus::Failed;
            }
            _ => {}
        }
    }

    /// The oldest numbered batch still in the log.
    ///
    /// Host notices are sent outside the pump's numbering (`seq` 0), so they
    /// are skipped: a listener replaying from 0 has not missed them.
    fn retained_from(&self) -> u64 {
        self.log
            .iter()
            .map(|batch| batch.seq)
            .filter(|seq| *seq > 0)
            .min()
            .unwrap_or(self.cursor + 1)
    }

    pub(super) fn snapshot(&self, session_id: &str) -> SessionSnapshot {
        SessionSnapshot {
            session_id: session_id.to_string(),
            runtime_id: self.runtime_id.clone(),
            status: self.status,
            approval_mode: None,
            cursor: self.cursor,
            retained_from: self.retained_from(),
            cwd: self.cwd.clone(),
            title: self.title.clone(),
            model: self.model.clone(),
        }
    }

    pub(super) fn replay(&self, after_seq: u64) -> SessionReplay {
        SessionReplay {
            batches: self
                .log
                .iter()
                .filter(|batch| batch.seq > after_seq)
                .cloned()
                .collect(),
            complete: after_seq + 1 >= self.retained_from(),
            cursor: self.cursor,
        }
    }
}
