//! Minds Tool System — tool definitions, registry, execution, and permission.
//!
//! MTS is the infrastructure that lets agents call structured tools instead of
//! writing ad-hoc scripts. A tool is defined once (ToolManifest), registered in
//! a central registry (ToolRegistry), checked for permission
//! (ToolPermissionManager), validated (validate), executed (ToolExecutor), and
//! its result standardized (ToolResult) with large content moved to artifacts
//! (ArtifactStore).
//!
//! # Architecture
//!
//! ```text
//! ToolManifest → ToolRegistry → Permission Check → Schema Validation
//!     → ToolExecutor → ToolResult → Artifact (if large) → Trace → Audit
//! ```
//!
//! # Crate boundaries
//!
//! This crate does not depend on Tauri. It does not know about OMP wire types
//! directly — the OMP bridge is a thin adapter in `omp_bridge.rs` that converts
//! ToolManifests to HostToolDefinitions.

pub mod artifact;
pub mod audit;
pub mod docs;
pub mod executor;
pub mod export;
pub mod gateway;
pub mod health;
pub mod manifest;
pub mod mcp;
pub mod omp_bridge;
pub mod pack;
pub mod permission;
pub mod pipeline;
pub mod recipe;
pub mod registry;
pub mod reload;
pub mod result;
pub mod routing;
pub mod sandbox;
pub mod script;
pub mod security;
pub mod testing;
pub mod trace;
pub mod validate;
pub mod version;

// Re-export the most commonly used types at the crate root.
pub use artifact::{Artifact, ArtifactStore};
pub use audit::{AuditEntry, AuditEntryRef, AuditLog, AuditStatus, hash_args};
pub use docs::{generate_docs, generate_toc, generate_tool_doc};
pub use executor::{CancellationToken, ExecutionContext, NativeExecutor, ToolError, ToolExecutor};
pub use export::{ToolBundle, export_tools, generate_share_link};
pub use gateway::{
    APPROVAL_TIMEOUT, ApprovalAnswer, ApprovalAsk, CallContext, GatewayOutcome, Origin,
    SharedGateway, ToolApprover, ToolGateway,
};
pub use health::{
    HealthCheckConfig, HealthCheckResult, HealthMonitor, HealthStatus, HealthSummary,
};
pub use manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ScriptRuntime, ToolAnnotations, ToolCategory, ToolId,
    ToolManifest, ToolPack,
};
pub use mcp::{McpClient, McpExecutor, McpToolDefinition, MockMcpClient, StdioMcpClient};
pub use pack::{PackError, PackInfo, PackManager, PackStatus};
pub use permission::{
    PathArgRule, PermissionDecision, PolicyMode, RuleDecision, ToolPermissionManager, ToolRule,
};
pub use pipeline::{
    Pipeline, PipelineContext, PipelineExecutor, PipelineInput, PipelineResult, PipelineStage,
    StageResult, load_pipeline,
};
pub use recipe::{
    Recipe, RecipeContext, RecipeError, RecipeExecutor, RecipeInput, RecipeResult, RecipeStep,
};
pub use registry::{ToolContext, ToolRegistry, current_platform};
pub use reload::{FileEvent, FileWatcher, reload_recipes, reload_tool_manifests};
pub use result::{ToolContent, ToolMetadata, ToolResult, ToolStatus};
pub use routing::RoutingExecutor;
pub use sandbox::{
    ManifestLimits, ManifestLimitsExecutor, SandboxConfig, SandboxExecutor,
    validate_sandbox_compatibility,
};
pub use script::ScriptExecutor;
pub use security::{AuditResult, RiskLevel, SecurityAuditor, SecurityFinding};
pub use testing::{MockExecutor, TestFixture, ToolAssertions};
pub use trace::{ExecutionTrace, TraceBuilder, TraceEvent, TraceEventType, TraceStore};
pub use version::{VersionManager, VersionedTool};
