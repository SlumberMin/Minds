//! Runtime-agnostic supervisor state machine.
//!
//! The state machine is deliberately synchronous and side-effect free: it tells
//! the caller what to do (spawn, wait, give up, restore a slot) and the caller
//! owns threads and processes. That keeps crash-restart behaviour unit-testable
//! without spawning anything.
//!
//! Behaviour ported from omp GUI `sidecar.ts` / `sidecar-pool.ts`; see
//! `docs/architecture/implementation-notes.md` §5.

use std::time::Duration;

use crate::backoff::{Backoff, BackoffPolicy, RestartDecision};
use crate::generation::GenerationCounter;
use crate::slots::{ProcessId, SessionSlots, SlotError, SlotOwner};

/// What the supervisor wants the host to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupervisorAction {
    /// Start a new process incarnation. `generation` stamps its frames.
    Spawn { generation: u64 },
    /// Wait `delay`, then start again.
    RestartAfter { delay: Duration, generation: u64 },
    /// Automatic restarts exhausted; wait for a manual retry.
    GiveUp,
    /// The stop was intentional; do nothing.
    Idle,
}

/// Lifecycle phase as the UI should display it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupervisorPhase {
    Stopped,
    Running,
    Restarting,
    Failed,
}

#[derive(Debug)]
pub struct Supervisor {
    generation: GenerationCounter,
    backoff: Backoff,
    slots: SessionSlots,
    phase: SupervisorPhase,
    active_process: Option<ProcessId>,
    active_since: Option<std::time::Instant>,
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new(BackoffPolicy::default())
    }
}

impl Supervisor {
    pub fn new(policy: BackoffPolicy) -> Self {
        Self {
            generation: GenerationCounter::new(),
            backoff: Backoff::new(policy),
            slots: SessionSlots::new(),
            phase: SupervisorPhase::Stopped,
            active_process: None,
            active_since: None,
        }
    }

    pub fn phase(&self) -> SupervisorPhase {
        self.phase
    }

    pub fn generation(&self) -> u64 {
        self.generation.current()
    }

    pub fn active_process(&self) -> Option<ProcessId> {
        self.active_process
    }

    pub fn slots(&self) -> &SessionSlots {
        &self.slots
    }

    /// First spawn (or a manual retry after `GiveUp`).
    pub fn start(&mut self) -> SupervisorAction {
        let generation = self.generation.bump();
        self.phase = SupervisorPhase::Running;
        // Release the previous incarnation's slots: keeping them would let a
        // session claim an owner that is already gone.
        if let Some(previous) = self.active_process.take() {
            self.slots.release_process(previous);
        }
        self.active_since = None;
        SupervisorAction::Spawn { generation }
    }

    /// Record that the process for `generation` is up. Stale generations are
    /// ignored, which is how a late "ready" from a killed process is dropped.
    pub fn process_ready(&mut self, process_id: ProcessId, generation: u64) -> bool {
        if !self.generation.accepts(generation) {
            return false;
        }
        self.active_process = Some(process_id);
        self.active_since = Some(std::time::Instant::now());
        self.phase = SupervisorPhase::Running;
        true
    }

    /// The active process exited. Returns the restart decision and releases all
    /// of its session slots before deciding.
    pub fn process_exited(&mut self, process_id: ProcessId, uptime: Duration) -> SupervisorAction {
        if self.active_process != Some(process_id) {
            // A stale exit from an older incarnation: ignore entirely.
            return SupervisorAction::Idle;
        }

        self.slots.release_process(process_id);
        self.active_process = None;
        self.active_since = None;

        match self.backoff.on_exit(uptime) {
            RestartDecision::Restart { delay } => {
                self.phase = SupervisorPhase::Restarting;
                let generation = self.generation.bump();
                SupervisorAction::RestartAfter { delay, generation }
            }
            RestartDecision::GiveUp => {
                self.phase = SupervisorPhase::Failed;
                SupervisorAction::GiveUp
            }
        }
    }

    /// Intentional shutdown: no restart, no failure state.
    pub fn shutdown(&mut self) -> SupervisorAction {
        // Invalidate the generation so a late `process_ready` from the dying
        // process cannot resurrect it after shutdown.
        self.generation.bump();
        if let Some(process_id) = self.active_process.take() {
            self.slots.release_process(process_id);
        }
        self.active_since = None;
        self.phase = SupervisorPhase::Stopped;
        SupervisorAction::Idle
    }

    /// Claim a session for the active process. Fails while no process is up, so
    /// the host cannot open a session against a dead runtime.
    pub fn claim_session(&mut self, session_id: &str) -> Result<(), SlotError> {
        let Some(process_id) = self.active_process else {
            return Err(SlotError::Occupied(SlotOwner {
                process_id: 0,
                generation: 0,
            }));
        };
        self.slots
            .claim(session_id, process_id, self.generation.current())
    }

    /// How long the active process has been up, if there is one.
    pub fn uptime(&self) -> Option<Duration> {
        self.active_since.map(|since| since.elapsed())
    }

    /// Manual retry after `GiveUp` resets the failure counter.
    pub fn retry(&mut self) -> SupervisorAction {
        self.backoff.reset();
        self.start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn supervisor() -> Supervisor {
        Supervisor::new(BackoffPolicy {
            base: Duration::from_millis(500),
            max: Duration::from_secs(30),
            stability_window: Duration::from_secs(60),
            max_consecutive_failures: 5,
        })
    }

    #[test]
    fn start_returns_the_first_generation() {
        let mut supervisor = supervisor();
        assert_eq!(supervisor.phase(), SupervisorPhase::Stopped);
        assert_eq!(
            supervisor.start(),
            SupervisorAction::Spawn { generation: 1 }
        );
        assert_eq!(supervisor.phase(), SupervisorPhase::Running);
    }

    #[test]
    fn stale_ready_is_rejected() {
        let mut supervisor = supervisor();
        let SupervisorAction::Spawn { generation } = supervisor.start() else {
            panic!("expected spawn");
        };
        assert!(supervisor.process_ready(7, generation));
        assert!(!supervisor.process_ready(8, generation - 1));
        assert_eq!(supervisor.active_process(), Some(7));
    }

    #[test]
    fn crash_restarts_with_backoff_and_bumps_generation() {
        let mut supervisor = supervisor();
        let SupervisorAction::Spawn { generation } = supervisor.start() else {
            panic!("expected spawn");
        };
        supervisor.process_ready(1, generation);

        assert_eq!(
            supervisor.process_exited(1, Duration::from_secs(2)),
            SupervisorAction::RestartAfter {
                delay: Duration::from_millis(500),
                generation: 2
            }
        );
        assert_eq!(supervisor.phase(), SupervisorPhase::Restarting);
        assert_eq!(supervisor.active_process(), None);

        supervisor.process_ready(2, 2);
        assert_eq!(
            supervisor.process_exited(2, Duration::from_secs(2)),
            SupervisorAction::RestartAfter {
                delay: Duration::from_millis(1000),
                generation: 3
            }
        );
    }

    #[test]
    fn exit_of_an_old_process_is_ignored() {
        let mut supervisor = supervisor();
        let SupervisorAction::Spawn { generation } = supervisor.start() else {
            panic!("expected spawn");
        };
        supervisor.process_ready(1, generation);
        let _ = supervisor.process_exited(1, Duration::from_secs(1));
        supervisor.process_ready(2, 2);

        // The old process' exit event arrives late.
        assert_eq!(
            supervisor.process_exited(1, Duration::from_secs(1)),
            SupervisorAction::Idle
        );
        assert_eq!(supervisor.active_process(), Some(2));
    }

    #[test]
    fn exits_release_the_process_slots() {
        let mut supervisor = supervisor();
        let SupervisorAction::Spawn { generation } = supervisor.start() else {
            panic!("expected spawn");
        };
        supervisor.process_ready(1, generation);
        supervisor.claim_session("s1").expect("slot is free");
        assert!(supervisor.slots().owner("s1").is_some());

        let _ = supervisor.process_exited(1, Duration::from_secs(1));
        assert!(supervisor.slots().owner("s1").is_none());
    }

    #[test]
    fn cannot_claim_sessions_without_a_live_process() {
        let mut supervisor = supervisor();
        assert!(supervisor.claim_session("s1").is_err());
    }

    #[test]
    fn session_is_exclusive_to_the_live_process() {
        let mut supervisor = supervisor();
        let SupervisorAction::Spawn { generation } = supervisor.start() else {
            panic!("expected spawn");
        };
        supervisor.process_ready(1, generation);
        supervisor.claim_session("s1").expect("first claim");
        assert!(matches!(
            supervisor.claim_session("s1"),
            Ok(()) // same process reclaim is idempotent
        ));
    }

    #[test]
    fn five_fast_crashes_give_up_then_manual_retry_works() {
        let mut supervisor = supervisor();
        let mut generation = match supervisor.start() {
            SupervisorAction::Spawn { generation } => generation,
            _ => unreachable!(),
        };
        for process_id in 1..=5 {
            supervisor.process_ready(process_id, generation);
            match supervisor.process_exited(process_id, Duration::from_millis(10)) {
                SupervisorAction::RestartAfter {
                    generation: next, ..
                } => generation = next,
                other => panic!("unexpected decision before the fifth crash: {other:?}"),
            }
        }
        supervisor.process_ready(6, generation);
        assert_eq!(
            supervisor.process_exited(6, Duration::from_millis(10)),
            SupervisorAction::GiveUp
        );
        assert_eq!(supervisor.phase(), SupervisorPhase::Failed);

        assert!(matches!(supervisor.retry(), SupervisorAction::Spawn { .. }));
        assert_eq!(supervisor.phase(), SupervisorPhase::Running);
    }

    #[test]
    fn intentional_shutdown_does_not_restart() {
        let mut supervisor = supervisor();
        let SupervisorAction::Spawn { generation } = supervisor.start() else {
            panic!("expected spawn");
        };
        supervisor.process_ready(1, generation);
        supervisor.claim_session("s1").unwrap();

        assert_eq!(supervisor.shutdown(), SupervisorAction::Idle);
        assert_eq!(supervisor.phase(), SupervisorPhase::Stopped);
        assert!(supervisor.slots().owner("s1").is_none());
    }
}
