//! Settings and model catalog for the workbench.
//!
//! Every read and write goes through the runtime's own `omp config` command.
//! Nothing here touches `config.yml` or `models.yml`: the CLI owns the layered
//! format and any unknown fields in it, and a second writer would eventually
//! disagree with it.

use tauri::State;

use minds_runtime_omp::settings::{self, ModelEntry, SettingEntry, SettingsError};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsRpcError {
    pub code: String,
    pub message: String,
}

impl From<SettingsError> for SettingsRpcError {
    fn from(error: SettingsError) -> Self {
        let code = match error {
            SettingsError::NoRuntime(_) => "no-runtime",
            SettingsError::Rejected(_) => "rejected",
            SettingsError::InvalidValue { .. } => "invalid-value",
            SettingsError::Malformed(_) => "malformed",
        };
        Self {
            code: code.into(),
            message: error.to_string(),
        }
    }
}

/// Path to the runtime executable, or the reason there is none.
fn executable() -> Result<std::path::PathBuf, SettingsRpcError> {
    minds_runtime::locate()
        .map(|info| info.path)
        .ok_or_else(|| SettingsRpcError {
            code: "no-runtime".into(),
            message: "没有找到 OMP Runtime".into(),
        })
}

/// Every setting the runtime exposes, with type, description and current value.
#[tauri::command]
pub async fn list_settings() -> Result<Vec<SettingEntry>, SettingsRpcError> {
    let executable = executable()?;
    settings::list(&executable).map_err(SettingsRpcError::from)
}

/// Change one setting.
///
/// The value is validated against the setting's type first: the CLI accepts an
/// arbitrary enum value and reports success, so a bad choice would be written
/// and only surface later.
#[tauri::command]
pub async fn set_setting(
    key: String,
    value: String,
    settings_cache: State<'_, std::sync::Mutex<Vec<SettingEntry>>>,
) -> Result<(), SettingsRpcError> {
    let executable = executable()?;
    let entry = {
        let cached = settings_cache.lock().expect("settings cache lock");
        cached.iter().find(|entry| entry.key == key).cloned()
    };
    // Fall back to a fresh read: the cache exists to avoid a CLI call per
    // keystroke, not to be a second source of truth.
    let entry = match entry {
        Some(entry) => entry,
        None => settings::list(&executable)?
            .into_iter()
            .find(|entry| entry.key == key)
            .ok_or_else(|| SettingsRpcError::from(SettingsError::Rejected(format!(
                "Unknown setting: {key}"
            ))))?,
    };
    settings::set(&executable, &entry, &value).map_err(SettingsRpcError::from)
}

/// Keep the settings list in the shell, so a value can be validated without
/// another CLI round trip.
#[tauri::command]
pub async fn cache_settings(
    settings_cache: State<'_, std::sync::Mutex<Vec<SettingEntry>>>,
) -> Result<(), SettingsRpcError> {
    let executable = executable()?;
    let entries = settings::list(&executable)?;
    let mut cached = settings_cache.lock().expect("settings cache lock");
    *cached = entries;
    Ok(())
}

/// Models the runtime can run.
#[tauri::command]
pub async fn list_models() -> Result<Vec<ModelEntry>, SettingsRpcError> {
    let executable = executable()?;
    settings::models(&executable).map_err(SettingsRpcError::from)
}
