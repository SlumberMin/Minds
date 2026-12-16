use super::{HostCommand, RpcError, SessionManager, State, answers};

/// Submit one host command to an open session.
///
/// An answer to an approval is reviewed here, before it can reach the runtime:
/// the host checks it against the request it recorded itself, the user's path
/// rules and the `PermissionRequest` hooks, and refuses anything that would
/// allow what those forbid (ADR-0012). It never approves on the user's behalf.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn submit_command(
    app: tauri::AppHandle,
    sessions: State<'_, SessionManager>,
    pending: State<'_, crate::approval::PendingApprovals>,
    policy: State<'_, crate::approval::ApprovalPolicyState>,
    workspaces: State<'_, std::sync::Mutex<minds_workspace::WorkspaceRegistry>>,
    policy_registry: State<'_, crate::policy_registry::PolicyRegistry>,
    session_id: String,
    command: HostCommand,
) -> Result<(), RpcError> {
    if matches!(command, HostCommand::SwitchSession { .. }) {
        return Err(RpcError::from("请从对话列表切换会话。".to_owned()));
    }
    // L4 task contract: prepend the structured block once the user actually
    // sends a prompt (ADR-0019, Q1-A). Recorded claims feed the evidence
    // observer for the turn verdict.
    let command = match command {
        HostCommand::Prompt { text, images } => {
            // A queued permission transition may outlive its UI. Never start a new
            // turn on the old launch mode. Answers and aborts must still work.
            if sessions.approval(&session_id).is_some_and(|binding| {
                super::open::launch_mode(binding.launch_mode)
                    != super::open::launch_mode(policy.get().mode)
            }) {
                return Err(RpcError::from(
                    "操作权限尚未切换，请在当前对话确认权限后重试。".to_owned(),
                ));
            }
            // L5: memory hits scoped to the session's workspace (ADR-0024).
            let located = sessions
                .snapshot(&session_id)
                .and_then(|snapshot| snapshot.cwd)
                .and_then(|cwd| {
                    let registry = workspaces.lock().ok()?;
                    let (id, _) = registry.locate(std::path::Path::new(&cwd))?;
                    let root = registry.root(&id).ok().map(std::path::Path::to_path_buf);
                    Some((id, root))
                });
            let (workspace_id, workspace_root) = match located {
                Some((id, root)) => (Some(id), root),
                None => (None, None),
            };
            // ADR-0029: explicit "记住：" lines in the user's own prompt become
            // Confirm cards; nothing is written until the user accepts.
            // If session override is enabled, candidates are auto-approved.
            if !minds_intelligence_policy::is_passthrough(&text) {
                use tauri::Manager;
                let scope = workspace_id
                    .clone()
                    .map_or(minds_memory::Scope::Global, minds_memory::Scope::Project);
                let store = app
                    .path()
                    .app_data_dir()
                    .map(|base| {
                        minds_memory::MemoryStore::new(minds_memory::default_memory_root(&base))
                    })
                    .ok();
                if let (Some(store), Some((session, _))) = (store, policy_registry.get(&session_id))
                {
                    for card in session.memory.propose(&scope, &text, &store) {
                        let _ = sessions.inject(
                            &session_id,
                            minds_runtime::domain::RuntimeEvent::UiRequested { request: card },
                        );
                    }
                }
            }
            let text = match policy_registry.get(&session_id) {
                Some((session_policy, observer)) => {
                    session_policy.prepare(&app, workspace_id, workspace_root, text, &observer)
                }
                None => text,
            };
            HostCommand::Prompt { text, images }
        }
        other => other,
    };
    if let HostCommand::AnswerUi { answer } = &command {
        use tauri::Manager;
        return answers::route(
            &pending,
            &session_id,
            answer,
            &policy.for_session(&sessions, &session_id),
            &crate::approval::match_options(&app),
            |request| crate::approval::snapshot_before_write(&app, &workspaces, request),
            |destination| match destination {
                answers::Destination::Tool => app
                    .state::<crate::tool_approval::HostToolApprover>()
                    .resolve(answer)
                    .then_some(())
                    .ok_or_else(answers::unknown),
                answers::Destination::Memory => {
                    let base = app.path().app_data_dir().map_err(|e| RpcError {
                        code: "memory".into(),
                        message: e.to_string(),
                    })?;
                    let store =
                        minds_memory::MemoryStore::new(minds_memory::default_memory_root(&base));
                    policy_registry
                        .get(&session_id)
                        .ok_or_else(answers::unknown)?
                        .0
                        .memory
                        .try_resolve(&store, answer)
                        .map_err(|message| RpcError {
                            code: "memory".into(),
                            message,
                        })?
                        .map(|_| ())
                        .ok_or_else(answers::unknown)
                }
                answers::Destination::Runtime => sessions
                    .submit(&session_id, command.clone())
                    .map_err(RpcError::from),
            },
        );
    }
    if let HostCommand::SwitchModel { provider, model_id } = command {
        return crate::commands::settings::switch_model(app, session_id, provider, model_id)
            .map_err(|err| RpcError::from(err.message));
    }
    sessions
        .submit(&session_id, command)
        .map_err(RpcError::from)
}
