//! The fallback for a new host tool call. Per-tool rules and mandatory
//! confirmations are still evaluated by the shared gateway (ADR-0018).

use minds_runtime::approval::{PathAction, PathDecision, PolicyMode, evaluate};
use minds_runtime::hooks::{HookEvent, HookInput};
use minds_tool_system::{CallContext, PolicyMode as ToolMode, permission::path_args};
use serde_json::Value;

use super::SessionApproval;

impl SessionApproval {
    pub fn tool_mode(&self, ctx: &CallContext, tool: &str, args: &Value) -> ToolMode {
        let policy = self.review_policy();
        match policy.mode {
            PolicyMode::ReadOnly => return ToolMode::ReadOnly,
            PolicyMode::AskBeforeWrite => return ToolMode::AskBeforeWrite,
            PolicyMode::Yolo => {}
        }

        // Preserve the normal card for protected targets and scripts. Hooks
        // run only on the user's answer, never while deciding whether to ask.
        let input = HookInput {
            event: HookEvent::PermissionRequest,
            session_id: Some(ctx.session_id.clone()),
            tool: Some(tool.into()),
            call_id: None,
            paths: Vec::new(),
        };
        let mut ask = policy.hooks.iter().any(|hook| hook.matches(&input));
        let mut paths = path_args(args);
        if let Some(root) = &ctx.workspace {
            if paths.is_empty() {
                paths.push(root.to_string_lossy().into_owned());
            } else {
                let resolved: Vec<_> = paths
                    .iter()
                    .filter(|path| std::path::Path::new(path).is_relative())
                    .map(|path| root.join(path).to_string_lossy().into_owned())
                    .collect();
                paths.extend(resolved);
            }
        }
        for path in paths {
            let result = evaluate(&policy.rules, &path, PathAction::Write, &self.options);
            if result.rule.is_none() {
                continue;
            }
            match result.decision {
                PathDecision::Deny => return ToolMode::ReadOnly,
                PathDecision::Ask => ask = true,
                PathDecision::Allow => {}
            }
        }
        if ask {
            ToolMode::AskBeforeWrite
        } else {
            ToolMode::Yolo
        }
    }
}
