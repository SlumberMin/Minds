//! Runtime-agnostic discovery and supervision for agent runtimes.
//!
//! Phase 0 implements discovery of the Oh My Pi (`omp`) executable: candidate
//! locations and a tolerant `--version` probe. Supervision and the
//! `RuntimeAdapter` trait arrive with Phase 1 — see
//! `docs/process/migration-plan.md` and `docs/architecture/runtime-adapter.md`.

pub mod discovery;

pub use discovery::{RuntimeInfo, RuntimeSource, RuntimeVersion, locate, parse_version, probe};
