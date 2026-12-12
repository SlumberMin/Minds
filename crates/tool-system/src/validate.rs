//! Schema validation — re-exported from `minds-schema-validator`.
//!
//! The implementation moved to its own crate in roadmap Phase 3 so the
//! gateway and any future caller share one structured validator. This
//! module keeps the old path working for existing callers.

pub use minds_schema_validator::{ValidationIssue, validate_args};
