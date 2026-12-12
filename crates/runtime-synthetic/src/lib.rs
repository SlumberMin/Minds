//! Synthetic runtime adapter.
//!
//! Implements the same `RuntimeAdapter` contract as a real adapter, but instead
//! of spawning a runtime process it replays an [`EventScript`] on a worker
//! thread. This lets the whole desktop stack — supervisor, pump, IPC, UI — run
//! end-to-end with no OMP install, no credentials and no model.
//!
//! Scripts are shared with the TypeScript replay port; contract tests compare
//! the event sequences the two produce.

mod script;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use minds_runtime::adapter::{RuntimeAdapter, RuntimeError, ShutdownMode};
use minds_runtime::domain::{HostCommand, RuntimeDescriptor, RuntimeEvent, StopReason};

pub use script::{EventScript, ExpectMatch, ScriptFault, ScriptStep};

/// How the adapter handles `delay` steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Respect script delays (browser/desktop demo).
    Real,
    /// Skip delays (tests).
    Instant,
}

pub struct SyntheticAdapter {
    descriptor: RuntimeDescriptor,
    command_tx: Sender<HostCommand>,
    events_rx: Option<Receiver<RuntimeEvent>>,
    shutdown_tx: Sender<()>,
    worker: Option<JoinHandle<()>>,
    shutting_down: bool,
}

impl SyntheticAdapter {
    /// Build an adapter that will replay `script` once started.
    pub fn new(script: EventScript, clock: Clock) -> Self {
        let (command_tx, command_rx) = channel();
        let (events_tx, events_rx) = channel();
        let (shutdown_tx, shutdown_rx) = channel();

        let descriptor = script.runtime.clone();
        let worker = thread::Builder::new()
            .name(format!("synthetic-runtime-{}", descriptor.id))
            .spawn(move || replay(script, clock, command_rx, events_tx, shutdown_rx))
            .expect("spawn synthetic runtime thread");

        Self {
            descriptor,
            command_tx,
            events_rx: Some(events_rx),
            shutdown_tx,
            worker: Some(worker),
            shutting_down: false,
        }
    }

    /// Wait for the worker to finish (tests, orderly shutdown).
    pub fn join(mut self) {
        let _ = self.shutdown_tx.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl RuntimeAdapter for SyntheticAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError> {
        if self.shutting_down {
            return Err(RuntimeError::Rejected("runtime is shutting down".into()));
        }
        self.command_tx
            .send(command)
            .map_err(|_| RuntimeError::Rejected("runtime has stopped".into()))
    }

    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>> {
        self.events_rx.take()
    }

    fn shutdown(&mut self, _mode: ShutdownMode) -> Result<(), RuntimeError> {
        self.shutting_down = true;
        let _ = self.shutdown_tx.send(());
        Ok(())
    }
}

impl Drop for SyntheticAdapter {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Replay loop. Every exit path ends the event channel, which is how the pump
/// learns the runtime stopped.
fn replay(
    script: EventScript,
    clock: Clock,
    commands: Receiver<HostCommand>,
    events: Sender<RuntimeEvent>,
    shutdown: Receiver<()>,
) {
    let mut deferred: Vec<HostCommand> = Vec::new();
    for step in &script.steps {
        if shutdown.try_recv().is_ok() {
            return;
        }
        if !run_step(step, clock, &commands, &events, &shutdown, &mut deferred) {
            return;
        }
    }
    // Script exhausted: the synthetic runtime is done.
}

/// Execute one step. Returns `false` when replay must stop.
fn run_step(
    step: &ScriptStep,
    clock: Clock,
    commands: &Receiver<HostCommand>,
    events: &Sender<RuntimeEvent>,
    shutdown: &Receiver<()>,
    deferred: &mut Vec<HostCommand>,
) -> bool {
    match step {
        ScriptStep::Delay { ms } => wait_or_abort(Duration::from_millis(*ms), clock, shutdown),
        ScriptStep::Emit { event } => events.send(event.clone()).is_ok(),
        ScriptStep::Expect { matcher } => wait_for_command(matcher, commands, shutdown, deferred),
        ScriptStep::Fault { fault } => match fault {
            ScriptFault::Crash => {
                let _ = events.send(RuntimeEvent::Stopped {
                    reason: StopReason::Crashed,
                });
                false
            }
            ScriptFault::Hang => {
                // Stall until the host shuts the adapter down.
                let _ = shutdown.recv();
                false
            }
            ScriptFault::UnknownEvent => events
                .send(RuntimeEvent::Unknown {
                    wire_type: "synthetic.unknown".into(),
                    payload: serde_json::json!({
                        "note": "unrecognised frame from synthetic runtime"
                    }),
                })
                .is_ok(),
        },
    }
}

/// Block until a command matching `matcher` arrives. Non-matching commands are
/// held and re-offered to later steps, so an abort can jump the queue.
fn wait_for_command(
    matcher: &ExpectMatch,
    commands: &Receiver<HostCommand>,
    shutdown: &Receiver<()>,
    deferred: &mut Vec<HostCommand>,
) -> bool {
    loop {
        if shutdown.try_recv().is_ok() {
            return false;
        }
        if let Some(index) = deferred.iter().position(|command| matcher.accepts(command)) {
            deferred.remove(index);
            return true;
        }
        match commands.recv_timeout(Duration::from_millis(10)) {
            Ok(command) if matcher.accepts(&command) => return true,
            Ok(command) => deferred.push(command),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn wait_or_abort(duration: Duration, clock: Clock, shutdown: &Receiver<()>) -> bool {
    if clock == Clock::Instant {
        return shutdown.try_recv().is_err();
    }
    let deadline = std::time::Instant::now() + duration;
    while std::time::Instant::now() < deadline {
        if shutdown.try_recv().is_ok() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5).min(duration));
    }
    true
}
