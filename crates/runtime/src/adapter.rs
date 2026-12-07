//! The runtime-facing contract every adapter implements.
//!
//! The supervisor and the Tauri shell only ever see `RuntimeAdapter` and the
//! domain types; no adapter-specific protocol leaks through this module.

use std::sync::mpsc::Receiver;

use crate::domain::{
    HostCommand, RuntimeDescriptor, RuntimeEvent, RuntimeQuery, RuntimeQueryResult,
};

/// How hard to stop a runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownMode {
    /// Ask the runtime to end its current turn, then let it exit on its own.
    Graceful,
    /// End the process (and its children) immediately.
    Force,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    /// The runtime rejected a command or is not ready to accept it.
    Rejected(String),
    /// The runtime does not support the requested command or capability.
    Unsupported(String),
    /// The adapter failed internally (spawn, transport, shutdown).
    Adapter(String),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(message) => write!(f, "runtime rejected the command: {message}"),
            Self::Unsupported(message) => write!(f, "runtime does not support: {message}"),
            Self::Adapter(message) => write!(f, "runtime adapter failed: {message}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

/// A running runtime process (or an in-process synthetic equivalent).
///
/// Adapters are owned by the supervisor thread, so they only need `Send`.
pub trait RuntimeAdapter: Send {
    fn descriptor(&self) -> &RuntimeDescriptor;

    /// Hand a host command to the runtime.
    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError>;

    /// Ask the runtime a question that needs its answer (a round trip).
    ///
    /// The default is `Unsupported` so an adapter only pays for the queries it
    /// can actually serve; a synthetic test runtime needs none of them.
    fn query(&self, query: RuntimeQuery) -> Result<RuntimeQueryResult, RuntimeError> {
        let _ = query;
        Err(RuntimeError::Unsupported("queries".into()))
    }

    /// Take the event stream. Callable exactly once; later calls return `None`.
    ///
    /// The receiver ends when the runtime dies; an empty-but-open receiver is a
    /// healthy idle runtime.
    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>>;

    /// Stop the runtime. Idempotent.
    fn shutdown(&mut self, mode: ShutdownMode) -> Result<(), RuntimeError>;
}
