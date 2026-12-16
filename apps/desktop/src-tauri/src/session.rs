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

use crate::approval::SessionApproval;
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

mod close;
use close::Closing;
pub(crate) use close::SessionLease;
mod record;
mod worker;
use record::SessionRecord;
pub use record::{SessionReplay, SessionSnapshot, SessionStatus};
use worker::pump_loop;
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

struct LiveSession {
    controls: Sender<Control>,
    record: Arc<Mutex<SessionRecord>>,
    approval: Option<SessionApproval>,
    closing: Option<Closing>,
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
        self.open_with(session_id, factory, None, None, sink, config)
    }

    /// Open with an adapter that is already running.
    ///
    /// The pre-started process is used once; `factory` still backs every restart,
    /// because a crashed runtime cannot be revived and must be rebuilt.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn open_with(
        &self,
        session_id: String,
        factory: AdapterFactory,
        warm: Option<Box<dyn RuntimeAdapter>>,
        approval: Option<SessionApproval>,
        sink: BatchSink,
        config: PumpConfig,
    ) -> Result<RuntimeDescriptor, SessionError> {
        let lease = self.reserve(&session_id)?;
        self.start(lease, factory, warm, approval, sink, config)
    }

    pub(crate) fn start(
        &self,
        lease: SessionLease,
        factory: AdapterFactory,
        warm: Option<Box<dyn RuntimeAdapter>>,
        approval: Option<SessionApproval>,
        sink: BatchSink,
        config: PumpConfig,
    ) -> Result<RuntimeDescriptor, SessionError> {
        let session_id = lease.id.clone();
        let mut adapter = match warm {
            Some(adapter) => adapter,
            None => factory()?,
        };
        let descriptor = adapter.descriptor().clone();
        let events = adapter
            .take_events()
            .ok_or_else(|| SessionError::Runtime("adapter has no event stream".into()))?;

        let mut inner = self.inner.lock().expect("session manager lock");
        let (control_tx, control_rx) = channel();

        // Every batch is recorded on its way out, so a listener that arrives
        // late — or a session that never delivered its binding — can be
        // answered from the host's own view instead of waiting for an event
        // that has already been broadcast.
        let record = Arc::new(Mutex::new(SessionRecord::new(descriptor.id.clone())));
        let recorder = Arc::clone(&record);
        let recording_sink: BatchSink = Arc::new(move |mut batch: EventBatch| {
            batch
                .events
                .iter_mut()
                .for_each(crate::trace_observer::redact_failure);
            recorder.lock().expect("session record").observe(&batch);
            sink(batch);
        });

        inner.sessions.insert(
            session_id.clone(),
            LiveSession {
                controls: control_tx,
                record,
                approval,
                closing: None,
            },
        );
        drop(inner);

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
                // OMP joins its runtime thread in Drop. Keep the slot until then.
                drop(adapter);
                drop(lease);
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
        if session.closing.is_some() {
            return Err(SessionError::Runtime("会话正在关闭，请稍后重试。".into()));
        }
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

    pub fn approval(&self, session_id: &str) -> Option<SessionApproval> {
        let inner = self.inner.lock().expect("session manager lock");
        inner.sessions.get(session_id)?.approval.clone()
    }

    /// What the host knows about an open session, without asking the runtime.
    pub fn snapshot(&self, session_id: &str) -> Option<SessionSnapshot> {
        let inner = self.inner.lock().expect("session manager lock");
        let session = inner.sessions.get(session_id)?;
        if session.closing.is_some() {
            return None;
        }
        let record = session.record.lock().expect("session record");
        let mut snapshot = record.snapshot(session_id);
        snapshot.approval_mode = session.approval.as_ref().map(SessionApproval::current_mode);
        Some(snapshot)
    }

    /// Batches this session delivered after `after_seq`, for a listener that
    /// missed them. `None` when the host holds no such session.
    pub fn replay(&self, session_id: &str, after_seq: u64) -> Option<SessionReplay> {
        let inner = self.inner.lock().expect("session manager lock");
        let session = inner.sessions.get(session_id)?;
        let record = session.record.lock().expect("session record");
        Some(record.replay(after_seq))
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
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
mod tests;
