//! Evidence-based verification for Minds.
//!
//! Two halves: project checks (presets derived from workspace manifests,
//! real exit codes) sunk from `src-tauri` so any host can reuse them, and
//! the evidence gate that judges completion claims against structured
//! evidence only (ADR-0020). See `docs/architecture` §6.

pub mod checks;
pub mod gate;
pub mod receipts;
pub mod reports;
pub mod workspace;

pub use checks::{CheckPreset, CheckResult, REVIEW_ID};
pub use gate::{
    ClaimKind, ClaimVerdict, ContractSpec, Evidence, EvidenceSource, GateContext, GateReport,
    GateStatus,
};
