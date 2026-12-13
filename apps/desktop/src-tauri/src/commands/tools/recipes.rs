//! List and run the same immutable recipe. Only listing reads the filesystem.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use minds_tool_system::{
    ExecutionContext, Recipe, RecipeExecutor, RecipeResult, ToolError, ToolGateway,
    recipe::RecipeCatalog,
};
use serde_json::Value;

use super::RecipeSummary;
use crate::session::{SessionManager, SessionStatus};

fn read_catalog(dir: &Path) -> Result<RecipeCatalog, String> {
    let recipes = if dir
        .try_exists()
        .map_err(|e| format!("读取配方目录失败：{e}"))?
    {
        Recipe::load_dir(dir).map_err(|e| format!("加载配方失败：{e}"))?
    } else {
        Vec::new()
    };
    Ok(recipes
        .into_iter()
        .map(|r| (r.id.clone(), Arc::new(r)))
        .collect())
}

pub(super) fn refresh(dir: &Path, gateway: &ToolGateway) -> Result<Vec<RecipeSummary>, String> {
    let catalog = read_catalog(dir);
    // An invalid refresh must not leave a previous recipe executable by
    // the same ID. In-progress runs retain their original Arc.
    let catalog = match catalog {
        Ok(catalog) => catalog,
        Err(error) => {
            gateway
                .registry()
                .lock()
                .map_err(|e| format!("锁失败：{e}"))?
                .recipes
                .clear();
            return Err(error);
        }
    };
    let summaries = catalog
        .values()
        .map(|r| RecipeSummary {
            id: r.id.clone(),
            name: r.name.clone(),
            description: r.description.clone(),
            version: r.version.clone(),
            step_count: r.steps.len(),
        })
        .collect();
    gateway
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?
        .recipes = catalog;
    Ok(summaries)
}

pub(super) fn session_workspace(
    sessions: &SessionManager,
    id: &str,
) -> Result<Option<PathBuf>, String> {
    let snapshot = sessions
        .snapshot(id)
        .filter(|s| !id.trim().is_empty() && s.status == SessionStatus::Ready)
        .ok_or("发起会话未就绪或已关闭，请先打开会话")?;
    Ok(snapshot.cwd.map(PathBuf::from))
}

pub(super) fn run(
    gateway: &ToolGateway,
    sessions: &SessionManager,
    session_id: &str,
    recipe_id: &str,
    inputs: HashMap<String, Value>,
) -> Result<RecipeResult, String> {
    let recipe = gateway
        .registry()
        .lock()
        .map_err(|e| format!("锁失败：{e}"))?
        .recipes
        .get(recipe_id)
        .cloned()
        .ok_or("配方未列出，请刷新配方列表")?;
    let mut ctx = ExecutionContext::new(session_id.to_owned());
    ctx.workspace = session_workspace(sessions, session_id)?;

    RecipeExecutor::with_gateway(gateway)
        .execute_checked(&recipe, inputs, &ctx, || {
            let current =
                session_workspace(sessions, session_id).map_err(ToolError::PermissionDenied)?;
            if current != ctx.workspace {
                return Err(ToolError::PermissionDenied(
                    "发起会话的工作目录已变更".into(),
                ));
            }
            Ok(())
        })
        .map_err(|e| format!("执行配方失败：{e}"))
}

#[cfg(test)]
mod tests;
