//! Tool health monitoring — check tool availability and performance.
//!
//! This module provides health checking for tools, including availability
//! checks, performance metrics, and alert generation.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::executor::{ExecutionContext, ToolExecutor};
use crate::manifest::ToolManifest;

/// Health status of a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    /// Tool is healthy and responsive.
    Healthy,
    /// Tool is degraded but functional.
    Degraded,
    /// Tool is unhealthy or unresponsive.
    Unhealthy,
    /// Tool status is unknown.
    Unknown,
}

/// Health check result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckResult {
    /// Tool ID.
    pub tool_id: String,
    /// Health status.
    pub status: HealthStatus,
    /// Response time.
    pub response_time_ms: u64,
    /// Error message if unhealthy.
    pub error: Option<String>,
    /// When the check was performed.
    pub checked_at: String,
}

/// Health check configuration.
#[derive(Debug, Clone)]
pub struct HealthCheckConfig {
    /// Timeout for health checks.
    pub timeout: Duration,
    /// Whether to run a test execution.
    pub run_test: bool,
}

impl Default for HealthCheckConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(5),
            run_test: true,
        }
    }
}

/// Health monitor for tools.
pub struct HealthMonitor {
    results: HashMap<String, HealthCheckResult>,
}

impl HealthMonitor {
    /// Create a new health monitor.
    pub fn new() -> Self {
        Self {
            results: HashMap::new(),
        }
    }

    /// Check the health of a tool.
    pub fn check(
        &mut self,
        tool: &ToolManifest,
        executor: &dyn ToolExecutor,
        config: &HealthCheckConfig,
    ) -> HealthCheckResult {
        let start = Instant::now();

        let (status, error) = if config.run_test {
            // Try a test execution with empty args
            let ctx = ExecutionContext::new(format!("health-check-{}", tool.id));
            match executor.execute(tool, serde_json::json!({}), &ctx) {
                Ok(_) => (HealthStatus::Healthy, None),
                Err(e) => {
                    let status = if e.to_string().contains("timeout") {
                        HealthStatus::Degraded
                    } else {
                        HealthStatus::Unhealthy
                    };
                    (status, Some(e.to_string()))
                }
            }
        } else {
            // Just check if tool is registered
            (HealthStatus::Healthy, None)
        };

        let response_time_ms = start.elapsed().as_millis() as u64;

        let result = HealthCheckResult {
            tool_id: tool.id.clone(),
            status,
            response_time_ms,
            error,
            checked_at: chrono::Utc::now().to_rfc3339(),
        };

        self.results.insert(tool.id.clone(), result.clone());
        result
    }

    /// Get the last health check result for a tool.
    pub fn get_status(&self, tool_id: &str) -> Option<&HealthCheckResult> {
        self.results.get(tool_id)
    }

    /// Get all unhealthy tools.
    pub fn get_unhealthy(&self) -> Vec<&HealthCheckResult> {
        self.results
            .values()
            .filter(|r| r.status == HealthStatus::Unhealthy)
            .collect()
    }

    /// Get overall health summary.
    pub fn summary(&self) -> HealthSummary {
        let total = self.results.len();
        let healthy = self
            .results
            .values()
            .filter(|r| r.status == HealthStatus::Healthy)
            .count();
        let degraded = self
            .results
            .values()
            .filter(|r| r.status == HealthStatus::Degraded)
            .count();
        let unhealthy = self
            .results
            .values()
            .filter(|r| r.status == HealthStatus::Unhealthy)
            .count();

        HealthSummary {
            total,
            healthy,
            degraded,
            unhealthy,
        }
    }
}

impl Default for HealthMonitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Health summary statistics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthSummary {
    pub total: usize,
    pub healthy: usize,
    pub degraded: usize,
    pub unhealthy: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_monitor_tracks_results() {
        let monitor = HealthMonitor::new();
        assert_eq!(monitor.summary().total, 0);
    }
}
