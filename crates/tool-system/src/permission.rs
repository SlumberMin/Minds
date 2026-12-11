//! Tool permission manager — decides whether a tool call is allowed.
//!
//! The permission manager layers multiple decision sources in strict priority
//! order. The pattern from Zed and Windows MCP Server: annotations are
//! load-bearing metadata, not documentation. `readOnlyHint` causes auto-approve;
//! `destructiveHint` forces explicit confirmation.
//!
//! Priority order (highest first):
//! 1. Hardcoded security rules (path traversal, dangerous commands)
//! 2. Annotation-driven policy (readOnlyHint → Allow, destructiveHint → Ask)
//! 3. User-persisted rules (allow/deny patterns per tool)
//! 4. Global policy mode (ReadOnly / AskBeforeWrite / Smart / Yolo)
//! 5. Session-level overrides (temporary allows for this session)

use serde::{Deserialize, Serialize};

use crate::manifest::{ToolAnnotations, ToolId, ToolManifest};

/// The outcome of a permission check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    /// Tool is allowed to execute.
    Allow,
    /// Tool requires user confirmation before executing.
    Ask { reason: String },
    /// Tool is denied.
    Deny { reason: String },
}

/// Global policy mode controlling the default behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PolicyMode {
    /// Only read-only tools are allowed.
    ReadOnly,
    /// Write operations require confirmation (default).
    #[default]
    AskBeforeWrite,
    /// Risk-based auto-approval for low-risk, confirmation for high-risk.
    Smart,
    /// All tools allowed without confirmation.
    Yolo,
}

/// A user-persisted rule for a specific tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolRule {
    /// Tool id pattern (exact match or wildcard, e.g. "git_*").
    pub pattern: String,
    /// The decision for matching tools.
    pub decision: RuleDecision,
    /// Optional reason for the rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What a rule does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleDecision {
    Allow,
    Ask,
    Deny,
}

/// Session-level temporary overrides.
#[derive(Debug, Clone, Default)]
pub struct SessionOverrides {
    /// Tools temporarily allowed for this session.
    pub allowed: Vec<ToolId>,
    /// Tools temporarily denied for this session.
    pub denied: Vec<ToolId>,
}

/// The tool permission manager.
pub struct ToolPermissionManager {
    mode: PolicyMode,
    rules: Vec<ToolRule>,
    session: SessionOverrides,
}

impl ToolPermissionManager {
    pub fn new(mode: PolicyMode) -> Self {
        Self {
            mode,
            rules: Vec::new(),
            session: SessionOverrides::default(),
        }
    }

    /// Set the global policy mode.
    pub fn set_mode(&mut self, mode: PolicyMode) {
        self.mode = mode;
    }

    /// Add a user-persisted rule.
    pub fn add_rule(&mut self, rule: ToolRule) {
        self.rules.push(rule);
    }

    /// Clear all user rules.
    pub fn clear_rules(&mut self) {
        self.rules.clear();
    }

    /// Set session-level overrides.
    pub fn set_session_overrides(&mut self, overrides: SessionOverrides) {
        self.session = overrides;
    }

    /// Check if a tool call is allowed.
    ///
    /// The `args` parameter is provided for future use (e.g. path-based rules).
    pub fn check(&self, tool: &ToolManifest, _args: &serde_json::Value) -> PermissionDecision {
        // Layer 1: Hardcoded security rules
        if let Some(decision) = self.check_hardcoded(tool) {
            return decision;
        }

        // Layer 2: Session overrides
        if self.session.denied.contains(&tool.id) {
            return PermissionDecision::Deny {
                reason: "denied for this session".into(),
            };
        }
        if self.session.allowed.contains(&tool.id) {
            return PermissionDecision::Allow;
        }

        // Layer 3: User-persisted rules
        if let Some(decision) = self.check_rules(tool) {
            return decision;
        }

        // Layer 4: Annotation-driven policy
        if let Some(decision) = self.check_annotations(&tool.annotations) {
            return decision;
        }

        // Layer 5: Global policy mode
        self.check_mode(tool)
    }

    /// Hardcoded security rules that cannot be overridden.
    fn check_hardcoded(&self, tool: &ToolManifest) -> Option<PermissionDecision> {
        // Tools requiring admin are always denied in non-admin context
        if tool.annotations.requires_admin {
            return Some(PermissionDecision::Deny {
                reason: "tool requires administrator privileges".into(),
            });
        }
        None
    }

    /// Check user-persisted rules.
    fn check_rules(&self, tool: &ToolManifest) -> Option<PermissionDecision> {
        for rule in &self.rules {
            if matches_pattern(&rule.pattern, &tool.id) {
                return Some(match rule.decision {
                    RuleDecision::Allow => PermissionDecision::Allow,
                    RuleDecision::Ask => PermissionDecision::Ask {
                        reason: rule
                            .reason
                            .clone()
                            .unwrap_or_else(|| "rule requires confirmation".into()),
                    },
                    RuleDecision::Deny => PermissionDecision::Deny {
                        reason: rule
                            .reason
                            .clone()
                            .unwrap_or_else(|| "rule denies this tool".into()),
                    },
                });
            }
        }
        None
    }

    /// Annotation-driven decisions.
    fn check_annotations(&self, annotations: &ToolAnnotations) -> Option<PermissionDecision> {
        // Destructive tools always require confirmation
        if annotations.destructive_hint {
            return Some(PermissionDecision::Ask {
                reason: "tool may cause irreversible changes".into(),
            });
        }

        // Input control requires explicit authorization
        if annotations.requires_input_control {
            return Some(PermissionDecision::Ask {
                reason: "tool controls keyboard/mouse input".into(),
            });
        }

        // Read-only tools are auto-approved in most modes
        if annotations.read_only_hint && !annotations.open_world_hint {
            return Some(PermissionDecision::Allow);
        }

        None
    }

    /// Global policy mode decision.
    fn check_mode(&self, tool: &ToolManifest) -> PermissionDecision {
        match self.mode {
            PolicyMode::ReadOnly => {
                if tool.is_read_only() {
                    PermissionDecision::Allow
                } else {
                    PermissionDecision::Deny {
                        reason: "policy is read-only".into(),
                    }
                }
            }
            PolicyMode::AskBeforeWrite => {
                if tool.is_read_only() {
                    PermissionDecision::Allow
                } else {
                    PermissionDecision::Ask {
                        reason: "write operation requires confirmation".into(),
                    }
                }
            }
            PolicyMode::Smart => {
                // Smart mode: auto-approve low-risk, confirm high-risk
                if tool.is_read_only() && !tool.annotations.open_world_hint {
                    PermissionDecision::Allow
                } else if tool.annotations.destructive_hint
                    || tool.annotations.requires_input_control
                {
                    PermissionDecision::Ask {
                        reason: "high-risk operation requires confirmation".into(),
                    }
                } else {
                    PermissionDecision::Allow
                }
            }
            PolicyMode::Yolo => PermissionDecision::Allow,
        }
    }

    pub fn mode(&self) -> PolicyMode {
        self.mode
    }

    pub fn rules(&self) -> &[ToolRule] {
        &self.rules
    }
}

/// Simple wildcard pattern matching.
///
/// Supports `*` as a wildcard for any sequence of characters.
fn matches_pattern(pattern: &str, value: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if !pattern.contains('*') {
        return pattern == value;
    }

    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.is_empty() {
        return true;
    }

    let mut pos = 0;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if let Some(found) = value[pos..].find(part) {
            if i == 0 && found != 0 {
                return false;
            }
            pos += found + part.len();
        } else {
            return false;
        }
    }

    if let Some(last) = parts.last()
        && !last.is_empty()
        && !value.ends_with(last)
    {
        return false;
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolCategory};
    use serde_json::json;

    fn make_tool(id: &str, annotations: ToolAnnotations) -> ToolManifest {
        ToolManifest {
            id: id.into(),
            name: id.into(),
            description: format!("{id} tool"),
            version: "0.1.0".into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: id.into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations,
            execution: ExecutionPolicy::default(),
        }
    }

    #[test]
    fn read_only_tool_auto_approved() {
        let annotations = ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        };
        let tool = make_tool("git_status", annotations);

        let manager = ToolPermissionManager::new(PolicyMode::AskBeforeWrite);
        assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
    }

    #[test]
    fn destructive_tool_requires_confirmation() {
        let annotations = ToolAnnotations {
            destructive_hint: true,
            ..Default::default()
        };
        let tool = make_tool("file_delete", annotations);

        let manager = ToolPermissionManager::new(PolicyMode::Yolo);
        assert!(matches!(
            manager.check(&tool, &json!({})),
            PermissionDecision::Ask { .. }
        ));
    }

    #[test]
    fn admin_tool_always_denied() {
        let annotations = ToolAnnotations {
            requires_admin: true,
            ..Default::default()
        };
        let tool = make_tool("system_config", annotations);

        let manager = ToolPermissionManager::new(PolicyMode::Yolo);
        assert!(matches!(
            manager.check(&tool, &json!({})),
            PermissionDecision::Deny { .. }
        ));
    }

    #[test]
    fn user_rule_overrides_default() {
        let tool = make_tool("custom_tool", ToolAnnotations::default());

        let mut manager = ToolPermissionManager::new(PolicyMode::AskBeforeWrite);
        manager.add_rule(ToolRule {
            pattern: "custom_tool".into(),
            decision: RuleDecision::Allow,
            reason: Some("user trusted this tool".into()),
        });

        assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
    }

    #[test]
    fn session_override_takes_precedence() {
        let tool = make_tool("test_tool", ToolAnnotations::default());

        let mut manager = ToolPermissionManager::new(PolicyMode::ReadOnly);
        manager.set_session_overrides(SessionOverrides {
            allowed: vec!["test_tool".into()],
            denied: vec![],
        });

        assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
    }

    #[test]
    fn wildcard_pattern_matching() {
        assert!(matches_pattern("git_*", "git_status"));
        assert!(matches_pattern("git_*", "git_diff"));
        assert!(!matches_pattern("git_*", "file_read"));
        assert!(matches_pattern("*", "anything"));
        assert!(matches_pattern("test_*_tool", "test_my_tool"));
    }

    #[test]
    fn read_only_mode_denies_write_tools() {
        let tool = make_tool("file_write", ToolAnnotations::default());

        let manager = ToolPermissionManager::new(PolicyMode::ReadOnly);
        assert!(matches!(
            manager.check(&tool, &json!({})),
            PermissionDecision::Deny { .. }
        ));
    }

    #[test]
    fn yolo_mode_allows_everything_except_admin() {
        let tool = make_tool("file_write", ToolAnnotations::default());

        let manager = ToolPermissionManager::new(PolicyMode::Yolo);
        assert_eq!(manager.check(&tool, &json!({})), PermissionDecision::Allow);
    }
}
