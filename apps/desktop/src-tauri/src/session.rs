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

use minds_runtime::domain::{
    HostCommand, RuntimeDescriptor, RuntimeEvent, RuntimeQuery, RuntimeQueryResult, ThinkingLevel,
};
use minds_runtime::pump::{EventBatch, EventPump, PumpConfig};
use minds_runtime::slots::{SessionSlots, SlotError};
use minds_runtime::stuck::StuckDetector;
use minds_runtime::supervisor::{Supervisor, SupervisorAction};
use minds_runtime::{RuntimeAdapter, ShutdownMode};

/// Builds a fresh adapter. Called once on open and again after a crash, so the
/// supervisor can restart a dead runtime without the session manager knowing
/// which runtime it is.
pub type AdapterFactory =
    Arc<dyn Fn() -> Result<Box<dyn RuntimeAdapter>, SessionError> + Send + Sync>;

/// Where a batch goes. The Tauri layer implements this as an `emit`.
pub type BatchSink = Arc<dyn Fn(EventBatch) + Send + Sync>;

/// How many delivered batches a session keeps for replay.
///
/// A late listener only needs what it missed, and a bound keeps a long session
/// from growing without limit. 256 batches is far more than the gap a reconnect
/// or a slow listener can open.
const RETAINED_BATCHES: usize = 256;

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
struct SessionRecord {
    runtime_id: String,
    status: SessionStatus,
    cursor: u64,
    log: std::collections::VecDeque<EventBatch>,
    cwd: Option<String>,
    title: Option<String>,
    model: Option<SessionModel>,
}

impl SessionRecord {
    fn new(runtime_id: String) -> Self {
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

    fn observe(&mut self, batch: &EventBatch) {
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

    fn snapshot(&self, session_id: &str) -> SessionSnapshot {
        SessionSnapshot {
            session_id: session_id.to_string(),
            runtime_id: self.runtime_id.clone(),
            status: self.status,
            cursor: self.cursor,
            retained_from: self.retained_from(),
            cwd: self.cwd.clone(),
            title: self.title.clone(),
            model: self.model.clone(),
        }
    }

    fn replay(&self, after_seq: u64) -> SessionReplay {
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

/// The reply half of a query, boxed so `Control` keeps its `Debug` derive.
struct QueryJob(
    RuntimeQuery,
    Sender<Result<RuntimeQueryResult, minds_runtime::RuntimeError>>,
);

impl std::fmt::Debug for QueryJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("QueryJob").field(&self.0).finish()
    }
}

/// Messages the session owner thread reacts to.
#[derive(Debug)]
enum Control {
    Command(HostCommand),
    /// Renderer finished with a batch; lets the pump tighten its cadence.
    Ack(u64),
    /// A host question to answer through the adapter's query channel.
    Query(QueryJob),
    /// A host-made event (a tool approval card) joining the runtime's stream.
    Inject(Box<RuntimeEvent>),
    Stop(ShutdownMode),
}

#[derive(Debug)]
struct LiveSession {
    controls: Sender<Control>,
    record: Arc<Mutex<SessionRecord>>,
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
            // The renderer handles the event, so the capability is honest even
            // for the demo runtime; the fixture simply never emits one.
            subagents: true,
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
    /// Open without a pre-started adapter. Kept for tests, which have none.
    #[allow(dead_code)]
    pub fn open(
        &self,
        session_id: String,
        factory: AdapterFactory,
        sink: BatchSink,
        config: PumpConfig,
    ) -> Result<RuntimeDescriptor, SessionError> {
        self.open_with(session_id, factory, None, sink, config)
    }

    /// Open with an adapter that is already running.
    ///
    /// The pre-started process is used once; `factory` still backs every restart,
    /// because a crashed runtime cannot be revived and must be rebuilt.
    pub fn open_with(
        &self,
        session_id: String,
        factory: AdapterFactory,
        warm: Option<Box<dyn RuntimeAdapter>>,
        sink: BatchSink,
        config: PumpConfig,
    ) -> Result<RuntimeDescriptor, SessionError> {
        let mut adapter = match warm {
            Some(adapter) => adapter,
            None => factory()?,
        };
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

        // Every batch is recorded on its way out, so a listener that arrives
        // late — or a session that never delivered its binding — can be
        // answered from the host's own view instead of waiting for an event
        // that has already been broadcast.
        let record = Arc::new(Mutex::new(SessionRecord::new(descriptor.id.clone())));
        let recorder = Arc::clone(&record);
        let recording_sink: BatchSink = Arc::new(move |batch: EventBatch| {
            recorder.lock().expect("session record").observe(&batch);
            sink(batch);
        });

        inner.sessions.insert(
            session_id.clone(),
            LiveSession {
                controls: control_tx,
                record,
            },
        );
        drop(inner);

        let manager = self.clone();
        std::thread::Builder::new()
            .name(format!("session-{session_id}"))
            .spawn(move || {
                pump_loop(
                    events,
                    &mut adapter,
                    control_rx,
                    recording_sink,
                    config,
                    factory,
                );
                manager.forget(&session_id);
            })
            .map_err(|error| SessionError::Runtime(format!("spawn session thread: {error}")))?;

        Ok(descriptor)
    }

    pub fn submit(&self, session_id: &str, command: HostCommand) -> Result<(), SessionError> {
        self.send_control(session_id, Control::Command(command))
    }

    /// Ask the session's runtime a question that needs its answer. Blocks until
    /// the runtime replies; see `RuntimeAdapter::query` for what is supported.
    pub fn query(
        &self,
        session_id: &str,
        query: RuntimeQuery,
    ) -> Result<RuntimeQueryResult, SessionError> {
        let (reply, answer) = channel();
        self.send_control(session_id, Control::Query(QueryJob(query, reply)))?;
        answer
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| SessionError::Runtime("runtime did not answer the query".into()))?
            .map_err(|error| SessionError::Runtime(error.to_string()))
    }

    /// Put a host-made event into the session's stream, in order with the
    /// runtime's own, so it is batched, recorded and replayed like them.
    pub fn inject(&self, session_id: &str, event: RuntimeEvent) -> Result<(), SessionError> {
        self.send_control(session_id, Control::Inject(Box::new(event)))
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

    /// What the host knows about an open session, without asking the runtime.
    pub fn snapshot(&self, session_id: &str) -> Option<SessionSnapshot> {
        let inner = self.inner.lock().expect("session manager lock");
        let session = inner.sessions.get(session_id)?;
        let record = session.record.lock().expect("session record");
        Some(record.snapshot(session_id))
    }

    /// Batches this session delivered after `after_seq`, for a listener that
    /// missed them. `None` when the host holds no such session.
    pub fn replay(&self, session_id: &str, after_seq: u64) -> Option<SessionReplay> {
        let inner = self.inner.lock().expect("session manager lock");
        let session = inner.sessions.get(session_id)?;
        let record = session.record.lock().expect("session record");
        Some(record.replay(after_seq))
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

/// Owns the adapter for one session: drains events into the pump, flushes on the
/// pump's cadence, applies commands, and restarts a crashed runtime under the
/// supervisor's policy.
///
/// A session only ends when the user stops it or the supervisor gives up. An
/// accidental runtime exit is restarted with backoff, and the UI sees a notice
/// either way, so a restart is never silent.
fn pump_loop(
    mut events: std::sync::mpsc::Receiver<RuntimeEvent>,
    adapter: &mut Box<dyn RuntimeAdapter>,
    controls: std::sync::mpsc::Receiver<Control>,
    sink: BatchSink,
    config: PumpConfig,
    factory: AdapterFactory,
) {
    let mut pump = EventPump::with_config(config);
    // Watches for loops a model can get trapped in. It never aborts; a notice
    // with an abort button is offered instead (implementation notes §9).
    let mut stuck = StuckDetector::default();
    let mut supervisor = Supervisor::default();
    let mut generation = match supervisor.start() {
        SupervisorAction::Spawn { generation } => generation,
        _ => 1,
    };
    let _ = supervisor.process_ready(1, generation);
    let started_at = std::time::Instant::now();

    'session: loop {
        while let Ok(control) = controls.try_recv() {
            match control {
                Control::Command(command) => {
                    let _ = adapter.submit(command);
                }
                Control::Ack(seq) => pump.ack(seq),
                Control::Inject(event) => pump.push(*event),
                Control::Query(job) => {
                    let _ = job.1.send(adapter.query(job.0));
                }
                Control::Stop(mode) => {
                    let _ = adapter.shutdown(mode);
                    break 'session;
                }
            }
        }

        let mut crashed = false;
        loop {
            match events.try_recv() {
                Ok(event) => {
                    if let Some(pattern) = stuck.observe(&event) {
                        pump.push(RuntimeEvent::Notice {
                            notice: minds_runtime::domain::Notice {
                                level: minds_runtime::domain::NoticeLevel::Warning,
                                message: pattern.message(),
                                code: Some(pattern.code().to_string()),
                            },
                        });
                    }
                    pump.push(event);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    crashed = true;
                    break;
                }
            }
        }

        if let Some(batch) = pump.flush(std::time::Instant::now()) {
            sink(batch);
        }

        if crashed {
            // Deliver whatever the dead incarnation left behind before deciding.
            while let Ok(event) = events.try_recv() {
                pump.push(event);
            }
            if let Some(batch) = pump.flush(std::time::Instant::now()) {
                sink(batch);
            }

            let action = supervisor.process_exited(1, started_at.elapsed());
            match action {
                SupervisorAction::RestartAfter {
                    delay,
                    generation: next,
                } => {
                    crate::logging::warn(
                        "supervisor",
                        &format!("runtime exited; restarting in {delay:?} as generation {next}"),
                    );
                    sink(restart_notice(delay));
                    std::thread::sleep(delay);
                    match factory() {
                        Ok(mut fresh) => match fresh.take_events() {
                            Some(receiver) => {
                                events = receiver;
                                *adapter = fresh;
                                generation = next;
                                let _ = supervisor.process_ready(1, generation);
                                // A new process starts a new turn counter; the
                                // UI keeps its transcript because message ids
                                // come from the runtime and are unique per
                                // process.
                                continue 'session;
                            }
                            None => {
                                crate::logging::error(
                                    "supervisor",
                                    "restart produced no event stream",
                                );
                                sink(failure_notice("新进程没有事件流"));
                                break 'session;
                            }
                        },
                        Err(message) => {
                            crate::logging::error(
                                "supervisor",
                                &format!("restart failed: {message}"),
                            );
                            sink(failure_notice(&message.to_string()));
                            break 'session;
                        }
                    }
                }
                SupervisorAction::GiveUp => {
                    crate::logging::error("supervisor", "giving up after repeated start failures");
                    sink(failure_notice(
                        "Runtime 连续多次启动失败，已停止自动重启。请手动重试。",
                    ));
                    break 'session;
                }
                _ => break 'session,
            }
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

fn restart_notice(delay: Duration) -> EventBatch {
    EventBatch {
        seq: 0,
        events: vec![RuntimeEvent::Notice {
            notice: minds_runtime::domain::Notice {
                level: minds_runtime::domain::NoticeLevel::Warning,
                message: format!("Runtime 已退出，{} 毫秒后自动重启。", delay.as_millis()),
                code: Some("runtime.restart".into()),
            },
        }],
    }
}

fn failure_notice(message: &str) -> EventBatch {
    EventBatch {
        seq: 0,
        events: vec![
            RuntimeEvent::Notice {
                notice: minds_runtime::domain::Notice {
                    level: minds_runtime::domain::NoticeLevel::Error,
                    message: message.to_string(),
                    code: Some("runtime.restart-failed".into()),
                },
            },
            RuntimeEvent::Stopped {
                reason: minds_runtime::domain::StopReason::Crashed,
            },
        ],
    }
}

/// One session index for the whole app.
///
/// Its cache is keyed by file size and mtime, so a second `refresh` costs a
/// `read_dir` and a `stat` per session — but only if the instance survives.
/// Every command used to build its own, which meant the cache was always cold and
/// every command re-read every session file.
pub struct SessionIndexState(pub Mutex<minds_runtime_omp::SessionIndex>);

impl SessionIndexState {
    pub fn new() -> Self {
        Self(Mutex::new(minds_runtime_omp::SessionIndex::new()))
    }

    /// Run `action` against a refreshed index.
    pub fn with_report<T>(&self, action: impl FnOnce(minds_runtime_omp::IndexReport) -> T) -> T {
        let mut index = self.0.lock().expect("session index lock");
        action(index.refresh_default())
    }
}

impl Default for SessionIndexState {
    fn default() -> Self {
        Self::new()
    }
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

    /// A factory that rebuilds the same synthetic script on every call.
    fn synthetic_factory() -> AdapterFactory {
        Arc::new(|| {
            Ok(Box::new(SyntheticAdapter::new(script(), Clock::Instant))
                as Box<dyn RuntimeAdapter>)
        })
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
            .open("s1".into(), synthetic_factory(), sink.clone(), config)
            .expect("first open");
        let second = manager.open("s1".into(), synthetic_factory(), sink, config);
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
                synthetic_factory(),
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
    fn a_crashing_runtime_is_restarted_and_reported() {
        // crash-recovery.json ends with a `crash` fault, so the first event
        // stream disconnects. The supervisor must restart it and tell the user,
        // rather than the session silently dying.
        let crash_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../packages/runtime-contract/fixtures/crash-recovery.json");
        let raw = std::fs::read_to_string(crash_path).expect("fixture readable");
        let script: EventScript = serde_json::from_str(&raw).expect("fixture parses");

        let manager = SessionManager::new();
        let (batches, store) = collector();
        let factory: AdapterFactory = {
            let script = script.clone();
            Arc::new(move || {
                Ok(
                    Box::new(SyntheticAdapter::new(script.clone(), Clock::Instant))
                        as Box<dyn RuntimeAdapter>,
                )
            })
        };

        manager
            .open("crashy".into(), factory, batches, PumpConfig::default())
            .expect("open");
        manager
            .submit(
                "crashy",
                HostCommand::Prompt {
                    text: "go".into(),
                    images: vec![],
                },
            )
            .expect("prompt");

        // The restart notice is the observable proof that the supervisor acted.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut saw_restart = false;
        while std::time::Instant::now() < deadline {
            let seen = store
                .lock()
                .expect("batches")
                .iter()
                .flat_map(|batch| batch.events.iter())
                .any(|event| {
                    matches!(
                        event,
                        RuntimeEvent::Notice { notice }
                            if notice.code.as_deref() == Some("runtime.restart")
                    )
                });
            if seen {
                saw_restart = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(saw_restart, "a crash must restart and report");
        manager.close("crashy").expect("close");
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
                synthetic_factory(),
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
                synthetic_factory(),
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
        assert_eq!(record.cursor, 1, "an unnumbered batch is not a cursor");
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

    #[test]
    fn an_open_session_reports_its_binding_and_can_be_replayed() {
        let manager = SessionManager::new();
        let (sink, batches) = collector();
        manager
            .open(
                "s1".into(),
                synthetic_factory(),
                sink,
                PumpConfig::default(),
            )
            .expect("open");
        wait_for_event(&batches, |event| {
            matches!(event, RuntimeEvent::ModelChanged { .. })
        });

        let snapshot = manager.snapshot("s1").expect("the session is open");
        assert_eq!(snapshot.status, SessionStatus::Ready);
        assert_eq!(snapshot.cwd.as_deref(), Some("/projects/demo"));
        assert!(snapshot.cursor >= 1);
        assert!(snapshot.retained_from <= snapshot.cursor);

        let replay = manager.replay("s1", 0).expect("the session is open");
        assert!(replay.complete);
        assert!(!replay.batches.is_empty());
        manager.close("s1").expect("close");
    }

    #[test]
    fn an_unknown_session_has_neither_state_nor_replay() {
        let manager = SessionManager::new();
        assert!(manager.snapshot("nope").is_none());
        assert!(manager.replay("nope", 0).is_none());
    }

    #[test]
    fn a_closed_session_stops_reporting_state() {
        let manager = SessionManager::new();
        let (sink, _) = collector();
        manager
            .open(
                "s1".into(),
                synthetic_factory(),
                sink,
                PumpConfig::default(),
            )
            .expect("open");
        assert!(manager.snapshot("s1").is_some());
        manager.close("s1").expect("close");

        // The worker thread releases the slot asynchronously.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while manager.snapshot("s1").is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "the record outlived the session"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
