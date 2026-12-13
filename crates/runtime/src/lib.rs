//! Runtime-agnostic core for agent runtimes.
//!
//! - [`domain`]: Minds' own event and command model (shared wire contract with
//!   `packages/runtime-contract`);
//! - [`adapter`]: the `RuntimeAdapter` trait every runtime implements;
//! - [`supervisor`]: crash/restart state machine with generations and slots;
//! - [`pump`]: batching and backpressure between runtime and UI;
//! - [`discovery`]: locating the OMP executable (Phase 0).
//!
//! See `docs/architecture/runtime-adapter.md`.

pub mod adapter;
pub mod approval;
pub mod backoff;
pub mod console;
pub mod discovery;
pub mod domain;
pub mod download;
pub mod generation;
pub mod hooks;
pub mod prompt;
pub mod pump;
pub mod slots;
pub mod stuck;
pub mod supervisor;

pub use approval::resolve_dot_segments;

pub use adapter::{RuntimeAdapter, RuntimeError, ShutdownMode};
pub use backoff::{Backoff, BackoffPolicy, RestartDecision};
pub use discovery::{
    DiscoverySource, RuntimeInfo, RuntimeVersion, invalidate, locate, parse_version, probe,
    set_downloaded_runtime,
};
pub use domain::ExecutionState;
pub use generation::GenerationCounter;
pub use pump::{EventBatch, EventPump, PumpConfig};
pub use slots::{SessionSlots, SlotError, SlotOwner};
pub use stuck::{StuckConfig, StuckDetector, StuckPattern};
pub use supervisor::{Supervisor, SupervisorAction, SupervisorPhase};
