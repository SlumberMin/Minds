//! Tauri command surface. One module per domain; each command is a thin
//! adapter over a `crates/*` call — no business logic lives here.

pub mod agents;
pub mod approval;
pub mod capability;
pub mod checks;
pub mod engine;
pub mod git;
pub mod glass;
pub mod mcp;
pub mod memory;
pub mod personality;
pub mod providers;
pub mod runtime;
pub mod runtime_download;
pub mod session;
pub mod settings;
pub mod skills;
pub mod terminal;
pub mod tools;
pub mod trace;
pub mod workspace;
