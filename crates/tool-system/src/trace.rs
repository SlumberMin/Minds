//! Execution tracing — detailed step-by-step execution logs.
//!
//! This module provides detailed tracing of tool execution, including
//! step-by-step logs, timing information, and the ability to set breakpoints.

use std::time::Instant;

use serde::{Deserialize, Serialize};

/// A trace event during execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceEvent {
    /// Event timestamp (relative to trace start).
    pub timestamp_ms: u64,
    /// Event type.
    pub event_type: TraceEventType,
    /// Event message.
    pub message: String,
    /// Optional data payload.
    pub data: Option<serde_json::Value>,
}

/// Types of trace events.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TraceEventType {
    /// Execution started.
    Start,
    /// A step completed.
    StepComplete,
    /// An error occurred.
    Error,
    /// A breakpoint was hit.
    Breakpoint,
    /// Execution finished.
    Finish,
}

/// A complete execution trace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionTrace {
    /// Unique trace ID.
    pub id: String,
    /// Tool ID that was executed.
    pub tool_id: String,
    /// When the trace started.
    pub started_at: String,
    /// Total duration.
    pub duration_ms: u64,
    /// All events in order.
    pub events: Vec<TraceEvent>,
    /// Whether execution succeeded.
    pub success: bool,
}

/// Builder for creating execution traces.
pub struct TraceBuilder {
    id: String,
    tool_id: String,
    started_at: String,
    start_time: Instant,
    events: Vec<TraceEvent>,
}

impl TraceBuilder {
    /// Create a new trace builder.
    pub fn new(id: String, tool_id: String) -> Self {
        Self {
            id,
            tool_id,
            started_at: chrono::Utc::now().to_rfc3339(),
            start_time: Instant::now(),
            events: Vec::new(),
        }
    }

    /// Record a start event.
    pub fn start(&mut self) {
        self.events.push(TraceEvent {
            timestamp_ms: 0,
            event_type: TraceEventType::Start,
            message: "执行开始".to_string(),
            data: None,
        });
    }

    /// Record a step completion.
    pub fn step_complete(&mut self, step: &str, data: Option<serde_json::Value>) {
        self.events.push(TraceEvent {
            timestamp_ms: self.start_time.elapsed().as_millis() as u64,
            event_type: TraceEventType::StepComplete,
            message: format!("步骤完成：{step}"),
            data,
        });
    }

    /// Record an error.
    pub fn error(&mut self, message: &str) {
        self.events.push(TraceEvent {
            timestamp_ms: self.start_time.elapsed().as_millis() as u64,
            event_type: TraceEventType::Error,
            message: message.to_string(),
            data: None,
        });
    }

    /// Record a breakpoint hit.
    pub fn breakpoint(&mut self, location: &str) {
        self.events.push(TraceEvent {
            timestamp_ms: self.start_time.elapsed().as_millis() as u64,
            event_type: TraceEventType::Breakpoint,
            message: format!("断点：{location}"),
            data: None,
        });
    }

    /// Finish the trace and return the complete trace.
    pub fn finish(mut self, success: bool) -> ExecutionTrace {
        let duration_ms = self.start_time.elapsed().as_millis() as u64;
        self.events.push(TraceEvent {
            timestamp_ms: duration_ms,
            event_type: TraceEventType::Finish,
            message: if success {
                "执行成功".to_string()
            } else {
                "执行失败".to_string()
            },
            data: None,
        });

        ExecutionTrace {
            id: self.id,
            tool_id: self.tool_id,
            started_at: self.started_at,
            duration_ms,
            events: self.events,
            success,
        }
    }
}

/// Trace storage and retrieval.
pub struct TraceStore {
    traces: Vec<ExecutionTrace>,
}

impl TraceStore {
    /// Create a new trace store.
    pub fn new() -> Self {
        Self { traces: Vec::new() }
    }

    /// Store a trace.
    pub fn store(&mut self, trace: ExecutionTrace) {
        self.traces.push(trace);
    }

    /// Get a trace by ID.
    pub fn get(&self, id: &str) -> Option<&ExecutionTrace> {
        self.traces.iter().find(|t| t.id == id)
    }

    /// List all traces for a tool.
    pub fn list_for_tool(&self, tool_id: &str) -> Vec<&ExecutionTrace> {
        self.traces
            .iter()
            .filter(|t| t.tool_id == tool_id)
            .collect()
    }

    /// List recent traces.
    pub fn recent(&self, limit: usize) -> Vec<&ExecutionTrace> {
        self.traces.iter().rev().take(limit).collect()
    }
}

impl Default for TraceStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_builder_creates_valid_trace() {
        let mut builder = TraceBuilder::new("trace-1".into(), "tool-1".into());
        builder.start();
        builder.step_complete("step1", None);
        let trace = builder.finish(true);

        assert_eq!(trace.id, "trace-1");
        assert_eq!(trace.tool_id, "tool-1");
        assert!(trace.success);
        assert!(trace.events.len() >= 3);
    }
}
