//! Tauri entry for adding a custom provider; the merge logic lives in
//! `minds_runtime_omp::providers` so it is testable without tauri.

use minds_runtime_omp::providers::{NewProvider, insert_provider};

#[tauri::command]
pub fn add_custom_provider(provider: NewProvider) -> Result<(), String> {
    let directory =
        minds_runtime_omp::config_file::config_directory().ok_or("找不到 OMP 配置目录")?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let path = directory.join("models.yml");
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    let next = insert_provider(&current, &provider)?;
    std::fs::write(&path, next).map_err(|e| e.to_string())?;
    // The engine's model count comes from the official catalog; re-detect so
    // the wizard and header see the new provider without a restart.
    minds_runtime::invalidate();
    Ok(())
}
