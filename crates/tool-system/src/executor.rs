//! Tool executor — how tools actually run.
//!
//! The `ToolExecutor` trait is the interface every execution backend implements.
//! The `NativeExecutor` is a registry of Rust closures; other executors (script,
//! MCP, system) can be added without changing the trait.
//!
//! Execution context carries per-call state: session id, workspace, timeout,
//! cancellation token, and an optional trace recorder for observability.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use minds_agent_trace::recorder::TraceRecorder;

use crate::manifest::ToolManifest;
use crate::result::ToolResult;

/// A token that can be checked for cancellation.
///
/// Cheap to clone; the executor checks `is_cancelled()` periodically during
/// long-running operations.
#[derive(Debug, Clone)]
pub struct CancellationToken {
    inner: Arc<std::sync::atomic::AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.inner.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-call execution context.
pub struct ExecutionContext {
    /// The session that invoked this tool.
    pub session_id: String,
    /// The workspace root, if any.
    pub workspace: Option<PathBuf>,
    /// Maximum execution time.
    pub timeout: Duration,
    /// Cancellation token.
    pub cancel: CancellationToken,
    /// Optional trace recorder for observability.
    pub trace_recorder: Option<Arc<Mutex<TraceRecorder>>>,
    /// Tokio runtime handle entered on the worker thread, so native
    /// functions that call `Handle::current().block_on(...)` work instead of
    /// panicking on a bare std thread. `None` outside a runtime context.
    pub runtime_handle: Option<tokio::runtime::Handle>,
}

/// Lexically normalize a path: collapse `.`/`..` without touching the
/// filesystem (symlink escapes remain possible and are out of scope here).
pub fn lexical_normalize(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolve `path_str` against the call context, confining it to the
/// workspace when one is set.
///
/// Agent calls carry a workspace (supplied by the bridge from the session's
/// cwd): absolute paths outside it, and `..` escapes, are refused. Manual
/// (user-clicked) calls carry none and keep the legacy behaviour —
/// relative paths resolve against the process cwd, absolute paths pass.
pub fn resolve_workspace_path(
    ctx: &ExecutionContext,
    path_str: &str,
) -> Result<std::path::PathBuf, ToolError> {
    let raw = std::path::Path::new(path_str);
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else if let Some(workspace) = &ctx.workspace {
        workspace.join(raw)
    } else {
        raw.to_path_buf()
    };
    let Some(workspace) = &ctx.workspace else {
        return Ok(candidate);
    };
    let normalized = lexical_normalize(&candidate);
    let root = lexical_normalize(workspace);
    if normalized == root || normalized.starts_with(&root) {
        Ok(normalized)
    } else {
        Err(ToolError::PermissionDenied(format!(
            "path is outside the workspace: {path_str}"
        )))
    }
}

impl ExecutionContext {
    pub fn new(session_id: String) -> Self {
        Self {
            session_id,
            workspace: None,
            timeout: Duration::from_secs(30),
            cancel: CancellationToken::new(),
            trace_recorder: None,
            runtime_handle: tokio::runtime::Handle::try_current().ok(),
        }
    }

    pub fn with_workspace(mut self, workspace: PathBuf) -> Self {
        self.workspace = Some(workspace);
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_trace_recorder(mut self, recorder: Arc<Mutex<TraceRecorder>>) -> Self {
        self.trace_recorder = Some(recorder);
        self
    }
}

/// The interface every execution backend implements.
pub trait ToolExecutor: Send + Sync {
    /// Execute a tool with the given arguments.
    fn execute(
        &self,
        tool: &ToolManifest,
        args: Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError>;

    /// The name of this executor backend (for metadata).
    fn name(&self) -> &str;
}

/// Errors from the execution framework itself (not from the tool).
#[derive(Debug, Clone, thiserror::Error)]
pub enum ToolError {
    #[error("tool not found: {0}")]
    NotFound(String),
    #[error("schema validation failed: {0:?}")]
    ValidationFailed(Vec<String>),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("execution timed out after {0}ms")]
    TimedOut(u64),
    #[error("execution cancelled")]
    Cancelled,
    #[error("executor error: {0}")]
    Executor(String),
}

/// A native executor backed by registered Rust closures.
///
/// Each tool function is registered by name and looked up at execution time.
/// This is the primary executor for built-in tools.
pub struct NativeExecutor {
    functions: HashMap<String, NativeFunction>,
    /// Handle captured at construction (when built inside a runtime) and
    /// entered on worker threads; per-call contexts may also carry one.
    runtime_handle: Option<tokio::runtime::Handle>,
}

/// A registered native function.
type NativeFunction =
    Arc<dyn Fn(Value, &ExecutionContext) -> Result<ToolResult, ToolError> + Send + Sync>;

impl NativeExecutor {
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
            runtime_handle: tokio::runtime::Handle::try_current().ok(),
        }
    }

    /// Set the runtime handle entered on worker threads.
    pub fn with_runtime_handle(mut self, handle: tokio::runtime::Handle) -> Self {
        self.runtime_handle = Some(handle);
        self
    }

    /// Register a tool function by name.
    pub fn register<F>(&mut self, name: impl Into<String>, f: F)
    where
        F: Fn(Value, &ExecutionContext) -> Result<ToolResult, ToolError> + Send + Sync + 'static,
    {
        self.functions.insert(name.into(), Arc::new(f));
    }

    /// Check if a function is registered.
    pub fn has(&self, name: &str) -> bool {
        self.functions.contains_key(name)
    }

    /// Number of registered functions.
    pub fn len(&self) -> usize {
        self.functions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }
}

impl Default for NativeExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolExecutor for NativeExecutor {
    fn execute(
        &self,
        tool: &ToolManifest,
        args: Value,
        ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let function_name = match &tool.executor {
            crate::manifest::ExecutorRef::Native { function } => function,
            _ => {
                return Err(ToolError::Executor(format!(
                    "tool {} is not a native tool",
                    tool.id
                )));
            }
        };

        let function = self
            .functions
            .get(function_name)
            .ok_or_else(|| ToolError::NotFound(function_name.clone()))?;

        let start = Instant::now();

        // Check cancellation before starting
        if ctx.cancel.is_cancelled() {
            return Ok(ToolResult::cancelled(0));
        }

        // Begin trace span if recorder is present
        let call_id = format!("{}-{}", tool.id, start.elapsed().as_nanos());
        if let Some(ref recorder) = ctx.trace_recorder
            && let Ok(mut rec) = recorder.lock()
        {
            rec.begin_tool_span(None, &call_id, &tool.id, Some(&args));
        }

        // Real timeout (S5): run on a worker thread and stop waiting at the
        // deadline. A Rust thread cannot be killed, so a timed-out function
        // keeps running detached; its cancel token is set so well-behaved
        // functions stop, and its late result is discarded.
        let function = Arc::clone(function);
        let worker_handle = ctx
            .runtime_handle
            .clone()
            .or_else(|| self.runtime_handle.clone());
        let worker_ctx = ExecutionContext {
            session_id: ctx.session_id.clone(),
            workspace: ctx.workspace.clone(),
            timeout: ctx.timeout,
            cancel: ctx.cancel.clone(),
            trace_recorder: ctx.trace_recorder.clone(),
            runtime_handle: worker_handle.clone(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name(format!("tool-{}", tool.id))
            .spawn(move || {
                // Enter the runtime so Handle::current() works on this bare
                // thread; without it, functions using block_on panic here.
                let _guard = worker_handle.as_ref().map(|handle| handle.enter());
                let _ = tx.send(function(args, &worker_ctx));
            });
        let result = match spawned {
            Err(e) => Err(ToolError::Executor(format!("spawn tool thread: {e}"))),
            Ok(_) => match rx.recv_timeout(ctx.timeout) {
                Ok(result) => result,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    ctx.cancel.cancel();
                    Err(ToolError::TimedOut(ctx.timeout.as_millis() as u64))
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    Err(ToolError::Executor("tool function panicked".into()))
                }
            },
        };

        // Adjust duration and record trace
        match result {
            Ok(mut r) => {
                r.metadata.duration_ms = start.elapsed().as_millis() as u64;
                record_trace(&ctx.trace_recorder, &call_id, false);
                Ok(r)
            }
            Err(ref e @ ToolError::Cancelled) => {
                let duration = start.elapsed().as_millis() as u64;
                record_trace_error(&ctx.trace_recorder, &call_id, e);
                Ok(ToolResult::cancelled(duration))
            }
            Err(ref e @ ToolError::TimedOut(ms)) => {
                record_trace_error(&ctx.trace_recorder, &call_id, e);
                Ok(ToolResult::timed_out(ms))
            }
            Err(ref e) => {
                record_trace_error(&ctx.trace_recorder, &call_id, e);
                Err(e.clone())
            }
        }
    }

    fn name(&self) -> &str {
        "native"
    }
}

/// Record tool trace span completion.
fn record_trace(recorder: &Option<Arc<Mutex<TraceRecorder>>>, call_id: &str, is_error: bool) {
    if let Some(recorder) = recorder
        && let Ok(mut rec) = recorder.lock()
    {
        rec.finish_tool_span(call_id, None, is_error, None);
    }
}

/// Record a failed native tool call with its error text as classification
/// evidence, so the trace carries a structured category instead of a guess.
fn record_trace_error(
    recorder: &Option<Arc<Mutex<TraceRecorder>>>,
    call_id: &str,
    error: &ToolError,
) {
    if let Some(recorder) = recorder
        && let Ok(mut rec) = recorder.lock()
    {
        let (message, code) = match error {
            ToolError::NotFound(_) => ("tool not found".to_owned(), Some("tool-not-found")),
            ToolError::ValidationFailed(_) => (
                "schema validation failed".to_owned(),
                Some("invalid-argument"),
            ),
            ToolError::PermissionDenied(_) => {
                ("permission denied".to_owned(), Some("permission-denied"))
            }
            ToolError::TimedOut(_) => ("execution timed out".to_owned(), Some("timeout")),
            ToolError::Cancelled => ("execution cancelled".to_owned(), Some("cancelled")),
            ToolError::Executor(detail) => (detail.clone(), None),
        };
        rec.finish_tool_span_with_evidence(call_id, None, true, None, Some(&message), code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
    use serde_json::json;

    fn make_native_tool(id: &str, function: &str) -> ToolManifest {
        ToolManifest {
            id: id.into(),
            name: id.into(),
            description: "test".into(),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: function.into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        }
    }

    #[test]
    fn register_and_execute() {
        let mut executor = NativeExecutor::new();
        executor.register("echo", |args, _ctx| {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("empty");
            Ok(ToolResult::text(text, 0))
        });

        let tool = make_native_tool("echo", "echo");
        let ctx = ExecutionContext::new("test-session".into());
        let result = executor
            .execute(&tool, json!({"text": "hello"}), &ctx)
            .unwrap();

        assert!(result.is_success());
        assert_eq!(result.text_content(), Some("hello"));
    }

    #[test]
    fn unregistered_function_returns_not_found() {
        let executor = NativeExecutor::new();
        let tool = make_native_tool("missing", "nonexistent");
        let ctx = ExecutionContext::new("test".into());

        let err = executor.execute(&tool, json!({}), &ctx).unwrap_err();
        assert!(matches!(err, ToolError::NotFound(_)));
    }

    #[test]
    fn cancellation_before_execution() {
        let mut executor = NativeExecutor::new();
        executor.register("slow", |_args, _ctx| Ok(ToolResult::text("done", 1000)));

        let tool = make_native_tool("slow", "slow");
        let ctx = ExecutionContext::new("test".into());
        ctx.cancel.cancel();

        let result = executor.execute(&tool, json!({}), &ctx).unwrap();
        assert_eq!(result.status, crate::result::ToolStatus::Cancelled);
    }

    #[test]
    fn a_slow_native_function_times_out() {
        let mut executor = NativeExecutor::new();
        executor.register("slow", |_args, _ctx| {
            std::thread::sleep(Duration::from_secs(5));
            Ok(ToolResult::text("late", 0))
        });
        let tool = make_native_tool("slow", "slow");
        let ctx = ExecutionContext::new("t".into()).with_timeout(Duration::from_millis(100));
        let start = Instant::now();
        let result = executor.execute(&tool, json!({}), &ctx).unwrap();
        assert_eq!(result.status, crate::result::ToolStatus::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(ctx.cancel.is_cancelled());
    }

    #[test]
    fn cancellation_token_is_shared() {
        let token = CancellationToken::new();
        let clone = token.clone();

        assert!(!token.is_cancelled());
        clone.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn trace_recorder_records_tool_span() {
        use minds_agent_trace::{SpanKind, TraceStatus};

        let mut executor = NativeExecutor::new();
        executor.register("echo", |args, _ctx| {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("empty");
            Ok(ToolResult::text(text, 0))
        });

        let recorder = Arc::new(Mutex::new(TraceRecorder::new()));
        {
            let mut rec = recorder.lock().unwrap();
            rec.begin_trace(Some("test-session".into()), Some("test trace".into()));
        }

        let tool = make_native_tool("echo", "echo");
        let ctx =
            ExecutionContext::new("test-session".into()).with_trace_recorder(Arc::clone(&recorder));

        let result = executor
            .execute(&tool, json!({"text": "hello"}), &ctx)
            .unwrap();
        assert!(result.is_success());

        // Finish trace and check spans
        let (trace, spans) = {
            let mut rec = recorder.lock().unwrap();
            rec.finish_trace(TraceStatus::Completed);
            rec.take_completed().unwrap()
        };

        assert_eq!(trace.status, TraceStatus::Completed);
        // Should have one tool span
        let tool_spans: Vec<_> = spans
            .iter()
            .filter(|s| matches!(s.kind, SpanKind::Tool(_)))
            .collect();
        assert_eq!(tool_spans.len(), 1);
        assert_eq!(tool_spans[0].name, "tool:echo");
    }

    #[test]
    fn workspace_confinement_allows_inside_and_rejects_escape() {
        let workspace = std::path::PathBuf::from("/repo");
        let ctx = ExecutionContext::new("s".into()).with_workspace(workspace);
        assert!(resolve_workspace_path(&ctx, "src/main.rs").is_ok());
        assert!(resolve_workspace_path(&ctx, "/repo/src/main.rs").is_ok());
        assert!(resolve_workspace_path(&ctx, "../secret.txt").is_err());
        assert!(resolve_workspace_path(&ctx, "/etc/passwd").is_err());
        assert!(resolve_workspace_path(&ctx, "src/../../etc/passwd").is_err());
        // No workspace (manual calls): legacy behaviour passes through.
        let manual = ExecutionContext::new("m".into());
        assert!(resolve_workspace_path(&manual, "/etc/passwd").is_ok());
    }
}
