//! Agent page commands. Definitions are read from the same directories OMP
//! discovers, and disabling goes through OMP's own config command.

use std::path::PathBuf;
use tauri::State;

use minds_runtime_omp::{agents, config_file};
use minds_workspace::WorkspaceRegistry;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsRpcError {
    pub code: String,
    pub message: String,
}

impl From<agents::AgentsError> for AgentsRpcError {
    fn from(error: agents::AgentsError) -> Self {
        let code = match error {
            agents::AgentsError::NoRuntime(_) => "no-runtime",
            agents::AgentsError::Rejected(_) => "rejected",
            agents::AgentsError::Malformed(_) => "malformed",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

fn executable() -> Result<PathBuf, AgentsRpcError> {
    minds_runtime::locate()
        .map(|info| info.path)
        .ok_or_else(|| AgentsRpcError {
            code: "no-runtime".into(),
            message: "没有找到 OMP Runtime".into(),
        })
}

/// `<omp config dir>/agents` — the user-level directory OMP reads.
fn user_agent_dir() -> Option<PathBuf> {
    config_file::config_directory().map(|dir| dir.join("agents"))
}

/// `<workspace>/.omp/agents` — overrides user definitions of the same name.
fn project_agent_dir(
    workspaces: &State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: Option<&str>,
) -> Option<PathBuf> {
    workspace_id
        .and_then(|id| {
            workspaces
                .lock()
                .ok()
                .and_then(|registry| registry.root(id).ok().map(PathBuf::from))
        })
        .map(|root| root.join(".omp").join("agents"))
}

#[tauri::command]
pub fn agents_snapshot(
    workspaces: State<'_, std::sync::Mutex<WorkspaceRegistry>>,
    workspace_id: Option<String>,
) -> Result<agents::AgentsSnapshot, AgentsRpcError> {
    let config = config_file::config_directory();
    let disabled = config
        .as_ref()
        .map(|dir| agents::disabled_from(&config_file::user_values(dir)))
        .unwrap_or_default();
    let user = user_agent_dir();
    let project = project_agent_dir(&workspaces, workspace_id.as_deref());
    Ok(agents::discover(
        user.as_deref(),
        project.as_deref(),
        disabled,
    ))
}

/// Replace the complete disabled list; a full list keeps the toggle idempotent
/// and avoids a read-modify-write race between two quick clicks.
#[tauri::command]
pub fn agents_set_disabled(names: Vec<String>) -> Result<(), AgentsRpcError> {
    let executable = executable()?;
    agents::set_disabled(&executable, &names).map_err(AgentsRpcError::from)
}
