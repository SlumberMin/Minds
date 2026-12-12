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

use minds_runtime::approval::PathDecision::{Allow, Ask, Deny};
use minds_runtime::approval::decide::{DecisionInput, Opinion, decide};

use crate::manifest::{ToolAnnotations, ToolId, ToolManifest};

fn opinion_of(decision: PermissionDecision) -> Opinion {
    match decision {
        PermissionDecision::Allow => (Allow, String::new()),
        PermissionDecision::Ask { reason } => (Ask, reason),
        PermissionDecision::Deny { reason } => (Deny, reason),
    }
}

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

/// A rule on the paths a call names (S4): any path argument under `prefix`
/// gets `decision`. Judged right after the hardcoded rules, so a path deny wins.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathArgRule {
    pub prefix: String,
    pub decision: RuleDecision,
}

/// Argument keys treated as paths.
const PATH_KEYS: &[&str] = &[
    "path",
    "paths",
    "file",
    "dir",
    "directory",
    "cwd",
    "target",
    "source",
    "destination",
    "input",
    "output",
];

/// Every string argument under a path-like key, including inside arrays.
pub fn path_args(args: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(map) = args.as_object() {
        for (key, value) in map {
            let key = key.to_ascii_lowercase();
            if !(PATH_KEYS.contains(&key.as_str()) || key.ends_with("_path")) {
                continue;
            }
            match value {
                serde_json::Value::String(s) => out.push(s.clone()),
                serde_json::Value::Array(items) => {
                    out.extend(items.iter().filter_map(|v| v.as_str().map(str::to_owned)))
                }
                _ => {}
            }
        }
    }
    out
}

fn normalize(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    let trimmed = replaced.trim_end_matches('/');
    resolve_dot_segments(trimmed).to_ascii_lowercase()
}

/// Lexically resolve `.`/`..` so `C:/x/../secret` cannot dodge a prefix rule.
fn resolve_dot_segments(path: &str) -> String {
    let bytes = path.as_bytes();
    let (prefix, rest) = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        (&path[..2], &path[2..])
    } else if path.starts_with('/') {
        ("/", path)
    } else {
        ("", path)
    };
    let mut parts: Vec<&str> = Vec::new();
    for segment in rest.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if matches!(parts.last(), Some(&last) if last != "..") {
                    parts.pop();
                } else if prefix.is_empty() {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    match prefix {
        "/" => format!("/{joined}"),
        _ if prefix.len() == 2 => {
            if joined.is_empty() {
                format!("{prefix}/")
            } else {
                format!("{prefix}/{joined}")
            }
        }
        _ => joined,
    }
}

fn is_under(path: &str, prefix: &str) -> bool {
    let (p, q) = (normalize(path), normalize(prefix));
    p == q || p.starts_with(&format!("{q}/"))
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
    path_rules: Vec<PathArgRule>,
    session: SessionOverrides,
}

impl ToolPermissionManager {
    pub fn new(mode: PolicyMode) -> Self {
        Self {
            mode,
            rules: Vec::new(),
            path_rules: Vec::new(),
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

    /// Add a rule on path arguments.
    pub fn add_path_rule(&mut self, rule: PathArgRule) {
        self.path_rules.push(rule);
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
    /// Path arguments take part: a path rule matched by any path the call
    /// names is judged right after the hardcoded rules.
    pub fn check(&self, tool: &ToolManifest, args: &serde_json::Value) -> PermissionDecision {
        // Every source becomes one row of the shared table and the single
        // decision function decides (S8, ADR-0018); see `EVALUATION_ORDER`.
        let session = if self.session.denied.contains(&tool.id) {
            Some((Deny, "denied for this session".to_string()))
        } else if self.session.allowed.contains(&tool.id) {
            Some((Allow, "allowed for this session".to_string()))
        } else {
            None
        };
        let input = DecisionInput {
            hardcoded_deny: self.check_hardcoded(tool).map(|d| opinion_of(d).1),
            paths: path_args(args)
                .into_iter()
                .filter_map(|path| {
                    let rule = self
                        .path_rules
                        .iter()
                        .find(|r| is_under(&path, &r.prefix))?;
                    Some(match rule.decision {
                        RuleDecision::Allow => (Allow, String::new()),
                        RuleDecision::Ask => {
                            (Ask, format!("path rule requires confirmation for {path}"))
                        }
                        RuleDecision::Deny => (Deny, format!("path rule denies {path}")),
                    })
                })
                .collect(),
            session,
            tool_rule: self.check_rules(tool).map(opinion_of),
            annotation: self.check_annotations(&tool.annotations).map(opinion_of),
            mode: Some(opinion_of(self.check_mode(tool))),
        };
        let verdict = decide(&input);
        match verdict.decision {
            Allow => PermissionDecision::Allow,
            Ask => PermissionDecision::Ask {
                reason: verdict.reason,
            },
            Deny => PermissionDecision::Deny {
                reason: verdict.reason,
            },
        }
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
        // Screen capture reads whatever is on screen: always ask, even though
        // the tool itself changes nothing (read-only must not imply silent).
        if annotations.requires_screen_capture {
            return Some(PermissionDecision::Ask {
                reason: "tool captures screen content".into(),
            });
        }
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
    fn a_path_argument_under_a_denied_prefix_is_denied() {
        let tool = make_tool(
            "file_read",
            ToolAnnotations {
                read_only_hint: true,
                ..Default::default()
            },
        );
        let mut manager = ToolPermissionManager::new(PolicyMode::Yolo);
        manager.add_path_rule(PathArgRule {
            prefix: "C:\\secret".into(),
            decision: RuleDecision::Deny,
        });
        assert!(matches!(
            manager.check(&tool, &json!({"path": "c:/Secret/a.txt"})),
            PermissionDecision::Deny { .. }
        ));
        assert_eq!(
            manager.check(&tool, &json!({"path": "c:/secretive/a.txt"})),
            PermissionDecision::Allow
        );
        assert!(matches!(
            manager.check(&tool, &json!({"paths": ["x", "C:/secret"]})),
            PermissionDecision::Deny { .. }
        ));
    }

    #[test]
    fn a_session_allow_cannot_lift_a_path_deny() {
        let tool = make_tool("t", ToolAnnotations::default());
        let mut manager = ToolPermissionManager::new(PolicyMode::Yolo);
        manager.set_session_overrides(SessionOverrides {
            allowed: vec!["t".into()],
            denied: vec![],
        });
        manager.add_path_rule(PathArgRule {
            prefix: "/etc".into(),
            decision: RuleDecision::Deny,
        });
        assert!(matches!(
            manager.check(&tool, &json!({"path": "/etc/passwd"})),
            PermissionDecision::Deny { .. }
        ));
        assert_eq!(
            manager.check(&tool, &json!({"path": "/home"})),
            PermissionDecision::Allow
        );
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
