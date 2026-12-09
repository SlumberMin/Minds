//! Commands for the approval policy the host judges answers with (ADR-0012).

use tauri::{AppHandle, State};

use minds_runtime::approval::{ApprovalPolicy, ApprovalPreview};

use crate::approval::{ApprovalPolicyState, PendingApprovals, match_options, preview_for};
use crate::commands::session::RpcError;

/// The policy in force: path rules, hooks and the global mode.
#[tauri::command]
pub fn approval_policy(policy: State<'_, ApprovalPolicyState>) -> ApprovalPolicy {
    policy.get()
}

/// Replace the policy. The host owns it from here on, so the renderer writes
/// through instead of keeping its own copy.
#[tauri::command]
pub fn set_approval_policy(
    policy: State<'_, ApprovalPolicyState>,
    next: ApprovalPolicy,
) -> Result<ApprovalPolicy, RpcError> {
    policy.replace(next).map_err(|error| RpcError {
        code: "approval-policy-unsaved".into(),
        message: format!("审批策略没能保存：{error}"),
    })?;
    Ok(policy.get())
}

/// Back to the shipped presets, keeping the user's own rules.
#[tauri::command]
pub fn reset_approval_presets(
    policy: State<'_, ApprovalPolicyState>,
) -> Result<ApprovalPolicy, RpcError> {
    policy.reset_presets().map_err(|error| RpcError {
        code: "approval-policy-unsaved".into(),
        message: format!("审批策略没能保存：{error}"),
    })
}

/// What the card may show for a pending approval: path verdicts and the
/// choices the host would refuse. `None` when the host never saw this request,
/// which is the honest answer instead of a guess.
#[tauri::command]
pub fn review_approval(
    app: AppHandle,
    pending: State<'_, PendingApprovals>,
    policy: State<'_, ApprovalPolicyState>,
    session_id: String,
    request_id: String,
) -> Option<ApprovalPreview> {
    let request = pending.get(&session_id, &request_id)?;
    Some(preview_for(&policy.get(), &request, &match_options(&app)))
}
