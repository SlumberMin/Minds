//! Tauri command surface. One module per domain; each command is a thin
//! adapter over a `crates/*` call — no business logic lives here.

pub mod agents;
pub mod git;
pub mod mcp;
pub mod runtime;
pub mod skills;
pub mod runtime_download;
pub mod session;
pub mod settings;
pub mod terminal;
pub mod workspace;
