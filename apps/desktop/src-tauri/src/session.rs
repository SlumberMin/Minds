//! A tiny actor that owns live runtime sessions for the desktop shell.
//!
//! Everything runtime-facing is confined to this module: it accepts typed
//! commands, runs one adapter + event pump per session on a worker thread, and
//! emits batches through a callback (the Tauri layer forwards them to the
//! webview). The rest of the shell and the whole renderer only see domain
//! types from `minds_runtime::domain`.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use minds_runtime::domain::{HostCommand, RuntimeDescriptor, RuntimeEvent};
use minds_runtime::pump::{EventBatch, EventPump, PumpConfig};
use minds_runtime::slots::{SessionSlots, SlotError};
use minds_runtime::{RuntimeAdapter, ShutdownMode};

/// Where a batch goes. The Tauri layer implements this as an `emit`.
pub type BatchSink = Arc<dyn Fn(EventBatch) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// The session is already open.
    AlreadyOpen { session_id: String },
    /// No open session with that id.
    UnknownSession,
    /// The adapter rejected the command.
    Runtime(String),
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyOpen { session_id } => {
                write!(f, "session {session_id} is already open")
            }
            Self::UnknownSession => write!(f, "no such session"),
            Self::Runtime(message) => write!(f, "{message}"),
        }
    }
}

/// Messages the session owner thread reacts to.
#[derive(Debug)]
enum Control {
    Command(HostCommand),
    /// Renderer finished with a batch; lets the pump tighten its cadence.
    Ack(u64),
    Stop(ShutdownMode),
}

#[derive(Debug)]
struct LiveSession {
    controls: Sender<Control>,
}

/// Owns every open session. Cloneable handle over shared state.
#[derive(Clone)]
pub struct SessionManager {
    inner: Arc<Mutex<Inner>>,
}

/// Descriptor of the bundled synthetic runtime, for `list_runtimes`.
pub fn demo_descriptor() -> RuntimeDescriptor {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../packages/runtime-contract/fixtures/demo-conversation.json");
    match std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<minds_runtime_synthetic::EventScript>(&raw).ok())
    {
        Some(script) => script.runtime,
        None => fallback_descriptor(),
    }
}

fn fallback_descriptor() -> RuntimeDescriptor {
    RuntimeDescriptor {
        id: "synthetic:demo".into(),
        kind: minds_runtime::domain::RuntimeKind::Custom,
        display_name: "Synthetic Runtime".into(),
        version: None,
        source: minds_runtime::domain::RuntimeSource::Synthetic,
        capabilities: minds_runtime::domain::Capabilities {
            streaming: true,
            tool_calls: true,
            interrupt: true,
            ui_requests: true,
            approvals: true,
            session_list: false,
            subagents: false,
            model_switch: false,
        },
    }
}

struct Inner {
    slots: SessionSlots,
    sessions: std::collections::HashMap<String, LiveSession>,
    next_process_id: u64,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                slots: SessionSlots::new(),
                sessions: std::collections::HashMap::new(),
                next_process_id: 1,
            })),
        }
    }

    /// Open `session_id` with `adapter`, emitting batches to `sink`.
    ///
    /// Spawns one thread per session: it owns the pump loop and the event
    /// receiver, so the lock is never held while runtime work happens.
    pub fn open(
        &self,
        session_id: String,
        mut adapter: Box<dyn RuntimeAdapter>,
        sink: BatchSink,
        config: PumpConfig,
    ) -> Result<RuntimeDescriptor, SessionError> {
        let descriptor = adapter.descriptor().clone();
        let events = adapter
            .take_events()
            .ok_or_else(|| SessionError::Runtime("adapter has no event stream".into()))?;

        let mut inner = self.inner.lock().expect("session manager lock");
        let process_id = inner.next_process_id;
        inner.next_process_id += 1;

        match inner.slots.claim(&session_id, process_id, 1) {
            Ok(()) => {}
            Err(SlotError::Occupied(owner)) => {
                return Err(SessionError::AlreadyOpen {
                    session_id: format!("{session_id} (held by process {})", owner.process_id),
                });
            }
        }

        let (control_tx, control_rx) = channel();

        inner.sessions.insert(
            session_id.clone(),
            LiveSession {
                controls: control_tx,
            },
        );
        drop(inner);

        let manager = self.clone();
        std::thread::Builder::new()
            .name(format!("session-{session_id}"))
            .spawn(move || {
                pump_loop(events, adapter.as_mut(), control_rx, sink, config);
                manager.forget(&session_id);
            })
            .map_err(|error| SessionError::Runtime(format!("spawn session thread: {error}")))?;

        Ok(descriptor)
    }

    pub fn submit(&self, session_id: &str, command: HostCommand) -> Result<(), SessionError> {
        self.send_control(session_id, Control::Command(command))
    }

    pub fn ack(&self, session_id: &str, seq: u64) -> Result<(), SessionError> {
        self.send_control(session_id, Control::Ack(seq))
    }

    pub fn close(&self, session_id: &str) -> Result<(), SessionError> {
        self.send_control(session_id, Control::Stop(ShutdownMode::Graceful))
    }

    fn send_control(&self, session_id: &str, control: Control) -> Result<(), SessionError> {
        let inner = self.inner.lock().expect("session manager lock");
        let session = inner
            .sessions
            .get(session_id)
            .ok_or(SessionError::UnknownSession)?;
        session
            .controls
            .send(control)
            .map_err(|_| SessionError::Runtime("runtime has stopped".into()))
    }

    /// Sessions currently open. The renderer uses it to reconcile after a reload.
    pub fn open_sessions(&self) -> Vec<String> {
        let inner = self.inner.lock().expect("session manager lock");
        inner.sessions.keys().cloned().collect()
    }

    fn forget(&self, session_id: &str) {
        let mut inner = self.inner.lock().expect("session manager lock");
        inner.sessions.remove(session_id);
        inner.slots.release(session_id);
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Owns the adapter for one session: drains events into the pump, flushes on
/// the pump's cadence, and applies commands, acks and stop requests.
fn pump_loop(
    events: std::sync::mpsc::Receiver<RuntimeEvent>,
    adapter: &mut dyn RuntimeAdapter,
    controls: std::sync::mpsc::Receiver<Control>,
    sink: BatchSink,
    config: PumpConfig,
) {
    let mut pump = EventPump::with_config(config);
    let mut open = true;

    while open {
        while let Ok(control) = controls.try_recv() {
            match control {
                Control::Command(command) => {
                    let _ = adapter.submit(command);
                }
                Control::Ack(seq) => pump.ack(seq),
                Control::Stop(mode) => {
                    let _ = adapter.shutdown(mode);
                    open = false;
                }
            }
        }

        // Drain whatever is available; the receiver's own buffer is unbounded,
        // and the pump bounds growth by coalescing.
        loop {
            match events.try_recv() {
                Ok(event) => pump.push(event),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    open = false;
                    break;
                }
            }
        }

        if let Some(batch) = pump.flush(std::time::Instant::now()) {
            sink(batch);
        }

        std::thread::sleep(Duration::from_millis(2));
    }

    // Final drain: deliver anything still queued after the runtime stopped.
    while let Ok(event) = events.try_recv() {
        pump.push(event);
    }
    if let Some(batch) = pump.flush(std::time::Instant::now()) {
        sink(batch);
    }
    let _ = adapter.shutdown(ShutdownMode::Force);
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};

    fn script() -> EventScript {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../packages/runtime-contract/fixtures/demo-conversation.json");
        let raw = std::fs::read_to_string(path).expect("fixture readable");
        serde_json::from_str(&raw).expect("fixture parses")
    }

    fn collector() -> (BatchSink, Arc<Mutex<Vec<EventBatch>>>) {
        let batches = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&batches);
        let sink: BatchSink = Arc::new(move |batch| {
            store.lock().expect("batch store").push(batch);
        });
        (sink, batches)
    }

    fn wait_for_batches(batches: &Arc<Mutex<Vec<EventBatch>>>, minimum: usize) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if batches.lock().expect("batches").len() >= minimum {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!(
            "timed out waiting for {minimum} batches, saw {}",
            batches.lock().expect("batches").len()
        );
    }

    /// Wait until some batch contains an event satisfying `predicate`.
    fn wait_for_event(
        batches: &Arc<Mutex<Vec<EventBatch>>>,
        predicate: impl Fn(&RuntimeEvent) -> bool,
    ) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            let seen = batches
                .lock()
                .expect("batches")
                .iter()
                .flat_map(|batch| batch.events.iter().cloned())
                .any(|event| predicate(&event));
            if seen {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for the expected event");
    }

    #[test]
    fn opening_the_same_session_twice_is_rejected() {
        let manager = SessionManager::new();
        let (sink, _) = collector();
        let config = PumpConfig::default();

        manager
            .open(
                "s1".into(),
                Box::new(SyntheticAdapter::new(script(), Clock::Instant)),
                sink.clone(),
                config,
            )
            .expect("first open");
        let second = manager.open(
            "s1".into(),
            Box::new(SyntheticAdapter::new(script(), Clock::Instant)),
            sink,
            config,
        );
        assert!(matches!(second, Err(SessionError::AlreadyOpen { .. })));
        manager.close("s1").expect("close");
    }

    #[test]
    fn commands_reach_the_runtime_and_events_are_batched() {
        let manager = SessionManager::new();
        let (sink, batches) = collector();

        manager
            .open(
                "s1".into(),
                Box::new(SyntheticAdapter::new(script(), Clock::Instant)),
                sink,
                PumpConfig::default(),
            )
            .expect("open");

        manager
            .submit(
                "s1",
                HostCommand::Prompt {
                    text: "go".into(),
                    images: vec![],
                },
            )
            .expect("prompt");

        wait_for_batches(&batches, 1);
        wait_for_event(&batches, |event| {
            matches!(event, RuntimeEvent::TurnStarted { .. })
        });

        {
            let batches = batches.lock().expect("batches");
            assert_eq!(batches.first().map(|batch| batch.seq), Some(1));
        }
        manager.close("s1").expect("close");
    }

    #[test]
    fn submitting_to_an_unknown_session_fails() {
        let manager = SessionManager::new();
        assert_eq!(
            manager.submit("nope", HostCommand::Abort),
            Err(SessionError::UnknownSession)
        );
    }

    #[test]
    fn closing_releases_the_session_for_reopen() {
        let manager = SessionManager::new();
        let (sink, _) = collector();
        manager
            .open(
                "s1".into(),
                Box::new(SyntheticAdapter::new(script(), Clock::Instant)),
                sink.clone(),
                PumpConfig::default(),
            )
            .expect("open");
        manager.close("s1").expect("close");

        // The worker thread releases the slot asynchronously.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let result = manager.open(
                "s1".into(),
                Box::new(SyntheticAdapter::new(script(), Clock::Instant)),
                sink.clone(),
                PumpConfig::default(),
            );
            match result {
                Ok(_) => {
                    manager.close("s1").expect("close reopened");
                    break;
                }
                Err(SessionError::AlreadyOpen { .. }) => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "slot was never released"
                    );
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(other) => panic!("unexpected error: {other:?}"),
            }
        }
    }
}
