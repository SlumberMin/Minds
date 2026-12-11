//! Tool security audit — scan for permission risks and vulnerabilities.
//!
//! This module provides security auditing for tools, checking for common
//! permission risks, dependency vulnerabilities, and unsafe patterns.

use serde::{Deserialize, Serialize};

use crate::manifest::ToolManifest;

/// Security risk level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    /// No known risks.
    None,
    /// Low risk, acceptable for most use cases.
    Low,
    /// Medium risk, requires review.
    Medium,
    /// High risk, should be avoided.
    High,
    /// Critical risk, must not be used.
    Critical,
}

/// A security finding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityFinding {
    /// Finding ID.
    pub id: String,
    /// Risk level.
    pub risk: RiskLevel,
    /// Category of the finding.
    pub category: String,
    /// Description of the issue.
    pub description: String,
    /// Recommendation for mitigation.
    pub recommendation: String,
}

/// Security audit result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditResult {
    /// Tool ID.
    pub tool_id: String,
    /// Overall risk level.
    pub overall_risk: RiskLevel,
    /// All findings.
    pub findings: Vec<SecurityFinding>,
    /// When the audit was performed.
    pub audited_at: String,
}

/// Security auditor for tools.
pub struct SecurityAuditor;

impl SecurityAuditor {
    /// Create a new security auditor.
    pub fn new() -> Self {
        Self
    }

    /// Audit a tool for security issues.
    pub fn audit(&self, tool: &ToolManifest) -> AuditResult {
        let mut findings = Vec::new();

        // Check for admin requirements
        if tool.annotations.requires_admin {
            findings.push(SecurityFinding {
                id: "REQ_ADMIN".into(),
                risk: RiskLevel::High,
                category: "权限".into(),
                description: "工具需要管理员权限".into(),
                recommendation: "确认是否真的需要管理员权限，考虑是否可以降低权限要求".into(),
            });
        }

        // Check for destructive operations
        if tool.annotations.destructive_hint {
            findings.push(SecurityFinding {
                id: "DESTRUCTIVE".into(),
                risk: RiskLevel::Medium,
                category: "数据".into(),
                description: "工具执行破坏性操作".into(),
                recommendation: "确保有适当的确认机制和回滚能力".into(),
            });
        }

        // Check for open world access
        if tool.annotations.open_world_hint {
            findings.push(SecurityFinding {
                id: "OPEN_WORLD".into(),
                risk: RiskLevel::Medium,
                category: "网络".into(),
                description: "工具可以访问外部网络".into(),
                recommendation: "审查网络访问是否必要，考虑限制访问范围".into(),
            });
        }

        // Check for screen capture
        if tool.annotations.requires_screen_capture {
            findings.push(SecurityFinding {
                id: "SCREEN_CAPTURE".into(),
                risk: RiskLevel::High,
                category: "隐私".into(),
                description: "工具需要屏幕捕获权限".into(),
                recommendation: "确认屏幕捕获是否必要，注意隐私保护".into(),
            });
        }

        // Check for input control
        if tool.annotations.requires_input_control {
            findings.push(SecurityFinding {
                id: "INPUT_CONTROL".into(),
                risk: RiskLevel::High,
                category: "安全".into(),
                description: "工具可以控制输入设备".into(),
                recommendation: "确认输入控制是否必要，注意安全风险".into(),
            });
        }

        // Check dependencies
        for dep in &tool.dependencies {
            if dep.contains("eval") || dep.contains("exec") {
                findings.push(SecurityFinding {
                    id: "DANGEROUS_DEP".into(),
                    risk: RiskLevel::Critical,
                    category: "依赖".into(),
                    description: format!("依赖可能包含危险操作：{dep}"),
                    recommendation: "审查依赖项，确认是否安全".into(),
                });
            }
        }

        // Calculate overall risk
        let overall_risk = findings
            .iter()
            .map(|f| f.risk)
            .max()
            .unwrap_or(RiskLevel::None);

        AuditResult {
            tool_id: tool.id.clone(),
            overall_risk,
            findings,
            audited_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    /// Audit multiple tools.
    pub fn audit_all(&self, tools: &[ToolManifest]) -> Vec<AuditResult> {
        tools.iter().map(|t| self.audit(t)).collect()
    }
}

impl Default for SecurityAuditor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, ToolAnnotations, ToolCategory};

    #[test]
    fn auditor_detects_admin_requirement() {
        let auditor = SecurityAuditor::new();
        let tool = ToolManifest {
            id: "test".into(),
            name: "Test".into(),
            description: "Test tool".into(),
            version: "1.0.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: serde_json::json!({}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: "test".into(),
            },
            platform: vec![],
            dependencies: vec![],
            annotations: ToolAnnotations {
                requires_admin: true,
                ..Default::default()
            },
            execution: ExecutionPolicy::default(),
        };

        let result = auditor.audit(&tool);
        assert!(result.overall_risk >= RiskLevel::High);
        assert!(result.findings.iter().any(|f| f.id == "REQ_ADMIN"));
    }
}
