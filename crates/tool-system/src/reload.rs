//! Hot-reload support — watch tool definition files and reload on change.
//!
//! This module provides the ability to watch directories for changes to tool
//! definitions (YAML recipes, pack manifests) and automatically reload them
//! into the registry without restarting the application.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use crate::manifest::ToolManifest;
use crate::recipe::Recipe;

/// A file change event.
#[derive(Debug, Clone)]
pub enum FileEvent {
    /// A file was created.
    Created(PathBuf),
    /// A file was modified.
    Modified(PathBuf),
    /// A file was deleted.
    Deleted(PathBuf),
}

/// A watcher that monitors directories for file changes.
pub struct FileWatcher {
    paths: Vec<PathBuf>,
    _rx: Option<mpsc::Receiver<FileEvent>>,
}

impl FileWatcher {
    /// Create a new file watcher for the given paths.
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self { paths, _rx: None }
    }

    /// Start watching (polling-based for portability).
    pub fn start(&mut self) -> mpsc::Receiver<FileEvent> {
        let (tx, rx) = mpsc::channel();
        self._rx = Some(rx);

        let paths = self.paths.clone();
        let tx_clone = tx.clone();

        std::thread::spawn(move || {
            let mut last_modified: std::collections::HashMap<PathBuf, std::time::SystemTime> =
                std::collections::HashMap::new();

            loop {
                for path in &paths {
                    if path.is_dir() {
                        if let Ok(entries) = std::fs::read_dir(path) {
                            for entry in entries.flatten() {
                                let entry_path = entry.path();
                                if is_watched_file(&entry_path) {
                                    check_file_changes(&entry_path, &mut last_modified, &tx_clone);
                                }
                            }
                        }
                    } else if path.is_file() && is_watched_file(path) {
                        check_file_changes(path, &mut last_modified, &tx_clone);
                    }
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });

        // Return a new receiver since we consumed the first one
        let (_tx, new_rx) = mpsc::channel();
        new_rx
    }
}

fn is_watched_file(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext == "yaml" || ext == "yml" || ext == "json")
        .unwrap_or(false)
}

fn check_file_changes(
    path: &Path,
    last_modified: &mut std::collections::HashMap<PathBuf, std::time::SystemTime>,
    tx: &mpsc::Sender<FileEvent>,
) {
    if let Ok(metadata) = std::fs::metadata(path)
        && let Ok(modified) = metadata.modified()
    {
        let path_buf = path.to_path_buf();
        match last_modified.get(&path_buf) {
            None => {
                let _ = tx.send(FileEvent::Created(path_buf.clone()));
                last_modified.insert(path_buf, modified);
            }
            Some(&last) if modified > last => {
                let _ = tx.send(FileEvent::Modified(path_buf.clone()));
                last_modified.insert(path_buf, modified);
            }
            _ => {}
        }
    }
}

/// Reload recipes from a directory.
pub fn reload_recipes(dir: &Path) -> Result<Vec<Recipe>, String> {
    Recipe::load_dir(dir).map_err(|e| format!("重新加载配方失败：{e}"))
}

/// Reload tool manifests from a JSON file.
pub fn reload_tool_manifests(path: &Path) -> Result<Vec<ToolManifest>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(path).map_err(|e| format!("读取失败：{e}"))?;
    serde_json::from_str(&content).map_err(|e| format!("解析失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_watched_file_detects_yaml() {
        assert!(is_watched_file(Path::new("test.yaml")));
        assert!(is_watched_file(Path::new("test.yml")));
        assert!(is_watched_file(Path::new("test.json")));
        assert!(!is_watched_file(Path::new("test.txt")));
        assert!(!is_watched_file(Path::new("test.rs")));
    }
}
