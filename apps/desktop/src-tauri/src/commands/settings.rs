//! Settings and model catalog for the workbench.
//!
//! Reading is a file read; writing is a CLI call. That split is the whole point
//! of this module:
//!
//! - **values** live in `~/.omp/agent/config.yml`, which holds only what the
//!   user changed (67 bytes here, two keys) and reads in 0.09 ms;
//! - **the schema** (types, descriptions and choices for ~688 keys) is in no
//!   file, so it is fetched once with `omp config list --json` (~750 ms) and
//!   cached until the runtime version changes;
//! - **writes** go through `omp config set`, because the CLI owns the layered
//!   format, the project/global precedence and any fields a newer version adds.
//!
//! Going through the CLI for everything would make the settings page take three
//! quarters of a second to open, which is the difference between a native app
//! and a web page.

use std::path::{Path, PathBuf};

use tauri::{Manager, State};

use minds_runtime_omp::config_file;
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
fn executable() -> Result<PathBuf, SettingsRpcError> {
    minds_runtime::locate()
        .map(|info| info.path)
        .ok_or_else(|| SettingsRpcError {
            code: "no-runtime".into(),
            message: "没有找到 OMP Runtime".into(),
        })
}

/// The runtime version the schema is keyed by.
fn runtime_version() -> Option<String> {
    minds_runtime::locate().and_then(|info| info.version.map(|version| version.raw))
}

/// A settings page's worth of data: schema plus the values the user set.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub entries: Vec<SettingEntry>,
}

/// Load the schema, from cache when it matches the running runtime.
///
/// A missing cache, an unreadable one, or one from a different runtime version
/// all fall through to the CLI. The result is stored so the next open is instant.
fn load_schema(
    executable: &Path,
    directory: Option<&Path>,
) -> Result<Vec<SettingEntry>, SettingsRpcError> {
    let version = runtime_version();
    if let Some(directory) = directory {
        let cached = crate::settings::ShellSettings::load(directory);
        let same_version = match (&cached.settings_schema_version, &version) {
            (Some(cached), Some(running)) => cached == running,
            // With no version on either side the cache is the best available
            // answer; the alternative is a 750 ms wait on every open.
            (None, None) => true,
            _ => false,
        };
        if same_version
            && let Some(raw) = cached.settings_schema.as_deref()
            && let Ok(entries) = settings::parse_list(raw)
        {
            return Ok(entries);
        }
    }

    let entries = settings::list(executable)?;
    if let Some(directory) = directory
        && let Ok(raw) = settings::raw_list(executable)
    {
        let _ = crate::settings::ShellSettings::update(directory, |saved| {
            saved.settings_schema = Some(raw);
            saved.settings_schema_version = version;
        });
    }
    Ok(entries)
}

/// Overlay the values the user set onto the schema.
///
/// The runtime reports a default for every key, so a key absent from
/// `config.yml` keeps whatever the schema says — which is exactly what the
/// runtime itself would report.
fn apply_user_values(entries: &mut [SettingEntry], directory: Option<&Path>) {
    let Some(directory) = directory else { return };
    let values = config_file::user_values(directory);
    if values.is_empty() {
        return;
    }
    for entry in entries.iter_mut() {
        if let Some((_, value)) = values.iter().find(|(key, _)| key == &entry.key) {
            entry.value = Some(value.clone());
            // Marked so the UI can tell a user choice from a runtime default;
            // without it, 688 rows all look equally deliberate.
            entry.source = Some("user".to_string());
        }
    }
}

/// Settings ready to render.
#[tauri::command]
pub async fn settings_snapshot(
    app: tauri::AppHandle,
) -> Result<SettingsSnapshot, SettingsRpcError> {
    let executable = executable()?;
    let directory = app.path().app_config_dir().ok();
    let mut entries = load_schema(&executable, directory.as_deref())?;
    apply_user_values(&mut entries, config_file::config_directory().as_deref());
    Ok(SettingsSnapshot { entries })
}

/// A provider as `models.yml` declares it.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSummary {
    pub name: String,
    pub display_name: String,
    pub model_count: usize,
}

/// The model catalog, read straight from `models.yml`.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSnapshot {
    pub models: Vec<ModelEntry>,
    pub providers: Vec<ProviderSummary>,
}

/// Read providers and models from `models.yml`.
///
/// That file is YAML (a JSON object is valid YAML) and holds providers, models
/// and their limits, which is everything the page shows. No CLI call is needed,
/// so this is a file read. A YAML parser is used because OMP may write the file
/// in either JSON or YAML style, and a JSON parser would reject the latter.
fn read_models(directory: &Path) -> Option<ModelSnapshot> {
    let raw = std::fs::read_to_string(directory.join("models.yml")).ok()?;
    let parsed: serde_yml::Value = serde_yml::from_str(&raw).ok()?;
    let providers = parsed.get("providers")?.as_mapping()?;

    let mut models = Vec::new();
    let mut summaries = Vec::new();
    for (name_key, provider) in providers {
        let name = name_key.as_str().unwrap_or_default().to_string();
        let display_name = provider
            .get("name")
            .and_then(serde_yml::Value::as_str)
            .unwrap_or(&name)
            .to_string();
        let list = provider
            .get("models")
            .and_then(serde_yml::Value::as_sequence)
            .cloned()
            .unwrap_or_default();

        for model in &list {
            let id = model
                .get("id")
                .and_then(serde_yml::Value::as_str)
                .unwrap_or_default()
                .to_string();
            let strings = |key: &str| -> Vec<String> {
                model
                    .get(key)
                    .and_then(serde_yml::Value::as_sequence)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            models.push(ModelEntry {
                provider: name.clone(),
                kind: "chat".to_string(),
                selector: format!("{name}/{id}"),
                name: model
                    .get("name")
                    .and_then(serde_yml::Value::as_str)
                    .unwrap_or(&id)
                    .to_string(),
                context_window: model
                    .get("contextWindow")
                    .and_then(serde_yml::Value::as_i64),
                max_tokens: model.get("maxTokens").and_then(serde_yml::Value::as_i64),
                reasoning: model
                    .get("reasoning")
                    .and_then(serde_yml::Value::as_bool)
                    .unwrap_or(false),
                thinking: strings("thinking"),
                input: strings("input"),
                pricing_status: None,
                id,
            });
        }
        summaries.push(ProviderSummary {
            name: name.clone(),
            display_name,
            model_count: list.len(),
        });
    }
    Some(ModelSnapshot {
        models,
        providers: summaries,
    })
}

/// The model catalog for the settings page.
#[tauri::command]
pub async fn models_snapshot() -> ModelSnapshot {
    let empty = ModelSnapshot {
        models: Vec::new(),
        providers: Vec::new(),
    };
    let Some(directory) = config_file::config_directory() else {
        return empty;
    };
    read_models(&directory).unwrap_or(empty)
}

/// Change one setting.
///
/// The value is validated against the setting's type first: `omp config set`
/// accepts an arbitrary enum value and reports success (verified on 19.4.6), so
/// a bad choice would be written and only surface later.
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
    // Fall back to a fresh read: the cache is a convenience, not a second source
    // of truth.
    let entry = match entry {
        Some(entry) => entry,
        None => settings::list(&executable)?
            .into_iter()
            .find(|entry| entry.key == key)
            .ok_or_else(|| {
                SettingsRpcError::from(SettingsError::Rejected(format!("Unknown setting: {key}")))
            })?,
    };
    settings::set(&executable, &entry, &value).map_err(SettingsRpcError::from)
}

/// Keep the parsed schema where `set_setting` can validate against it.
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

/// Models the runtime can run, from the catalog command.
///
/// Kept alongside `models_snapshot` for callers that want the runtime's own
/// answer (built-ins and provider discovery) rather than `models.yml`.
#[tauri::command]
pub async fn list_models() -> Result<Vec<ModelEntry>, SettingsRpcError> {
    let executable = executable()?;
    settings::models(&executable).map_err(SettingsRpcError::from)
}

/// Refresh the cached schema now.
///
/// Run in the background after the window exists, so the first settings visit
/// never pays the 750 ms. Also fills the in-memory cache that `set_setting`
/// validates against.
#[tauri::command]
pub async fn warm_settings(app: tauri::AppHandle) -> Result<(), SettingsRpcError> {
    let executable = executable()?;
    let entries = settings::list(&executable)?;
    if let Ok(raw) = settings::raw_list(&executable)
        && let Ok(directory) = app.path().app_config_dir()
    {
        let _ = crate::settings::ShellSettings::update(&directory, |saved| {
            saved.settings_schema = Some(raw);
            saved.settings_schema_version = runtime_version();
        });
    }
    let cache = app.state::<std::sync::Mutex<Vec<SettingEntry>>>();
    if let Ok(mut cached) = cache.lock() {
        *cached = entries;
    }
    Ok(())
}

/// Switch the open session to another model.
///
/// Per session, not global: the runtime's `set_model` changes what this session
/// uses, which is the scope the user expects from a picker above a transcript.
/// A global default belongs in settings, and writing it means `models.yml`.
#[tauri::command]
pub fn switch_model(
    app: tauri::AppHandle,
    session_id: String,
    provider: String,
    model_id: String,
) -> Result<(), SettingsRpcError> {
    let sessions = app.state::<crate::session::SessionManager>();
    let policy = app
        .state::<crate::policy_registry::PolicyRegistry>()
        .get(&session_id);
    let command = minds_runtime::domain::HostCommand::SwitchModel {
        provider: provider.clone(),
        model_id: model_id.clone(),
    };
    sessions
        .submit(&session_id, command)
        .map_err(|error| SettingsRpcError {
            code: "session".into(),
            message: error.to_string(),
        })?;
    if let Some((policy, _)) = policy {
        policy.requested_model(provider, model_id);
    }
    Ok(())
}

/// Change how hard the model thinks for the open session.
///
/// The runtime clamps the level to what the active model accepts, so an
/// unsupported one is corrected there rather than rejected here.
#[tauri::command]
pub fn set_thinking_level(
    app: tauri::AppHandle,
    session_id: String,
    level: minds_runtime::domain::ThinkingLevel,
) -> Result<(), SettingsRpcError> {
    let sessions = app.state::<crate::session::SessionManager>();
    sessions
        .submit(
            &session_id,
            minds_runtime::domain::HostCommand::SetThinkingLevel { level },
        )
        .map_err(|error| SettingsRpcError {
            code: "session".into(),
            message: error.to_string(),
        })
}

/// Begin an OAuth login.
///
/// The flow continues as `open-url` and `input` UI requests on the session, so
/// the renderer must be watching them — that is why this takes a session id
/// rather than opening a side channel.
#[tauri::command]
pub fn begin_login(
    app: tauri::AppHandle,
    session_id: String,
    provider_id: String,
) -> Result<(), SettingsRpcError> {
    let sessions = app.state::<crate::session::SessionManager>();
    sessions
        .submit(
            &session_id,
            minds_runtime::domain::HostCommand::Login { provider_id },
        )
        .map_err(|error| SettingsRpcError {
            code: "session".into(),
            message: error.to_string(),
        })
}
