//! Tool pack — packaging and distribution of tool collections.
//!
//! A tool pack bundles related tools together for distribution. Packs can be
//! installed/uninstalled, have dependencies, and are versioned. This enables
//! a third-party ecosystem of tool extensions.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::manifest::ToolPack;
use crate::registry::ToolRegistry;

/// Pack installation status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PackStatus {
    /// Pack is installed and available.
    Installed,
    /// Pack is available but not installed.
    Available,
    /// Pack has an update available.
    UpdateAvailable,
    /// Pack is disabled by user.
    Disabled,
}

/// Pack metadata with installation info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackInfo {
    /// The pack definition.
    pub pack: ToolPack,
    /// Installation status.
    pub status: PackStatus,
    /// Installation path (if installed).
    pub install_path: Option<PathBuf>,
    /// Installed version (may differ from pack.version if update available).
    pub installed_version: Option<String>,
}

/// Pack manager — handles installation and discovery of tool packs.
pub struct PackManager {
    /// Directory where packs are installed.
    packs_dir: PathBuf,
    /// Registry of installed packs.
    installed: Vec<PackInfo>,
}

impl PackManager {
    /// Create a new pack manager with the given installation directory.
    pub fn new(packs_dir: PathBuf) -> Self {
        Self {
            packs_dir,
            installed: Vec::new(),
        }
    }

    /// Load pack metadata from a directory.
    pub fn load_pack(pack_dir: &Path) -> Result<ToolPack, PackError> {
        let manifest_path = pack_dir.join("pack.json");
        if !manifest_path.exists() {
            return Err(PackError::ManifestNotFound);
        }

        let content =
            std::fs::read_to_string(&manifest_path).map_err(|e| PackError::Io(e.to_string()))?;

        serde_json::from_str(&content).map_err(|e| PackError::InvalidManifest(e.to_string()))
    }

    /// Install a pack from a directory.
    pub fn install_pack(&mut self, source_dir: &Path) -> Result<PackInfo, PackError> {
        let pack = Self::load_pack(source_dir)?;

        // Check if already installed
        if self.installed.iter().any(|p| p.pack.id == pack.id) {
            return Err(PackError::AlreadyInstalled(pack.id));
        }

        // The pack id comes from the pack's own metadata: it must be a single
        // path component, or `../` could escape the packs directory and the
        // remove below would delete arbitrary directories.
        if pack.id.is_empty()
            || pack.id.contains('/')
            || pack.id.contains('\\')
            || pack.id == "."
            || pack.id == ".."
        {
            return Err(PackError::Io(format!("invalid pack id: {:?}", pack.id)));
        }
        // Create installation directory
        let install_dir = self.packs_dir.join(&pack.id);
        if install_dir.exists() {
            std::fs::remove_dir_all(&install_dir).map_err(|e| PackError::Io(e.to_string()))?;
        }

        // Copy pack files
        copy_dir_recursive(source_dir, &install_dir).map_err(|e| PackError::Io(e.to_string()))?;

        let info = PackInfo {
            pack: pack.clone(),
            status: PackStatus::Installed,
            install_path: Some(install_dir),
            installed_version: Some(pack.version.clone()),
        };

        self.installed.push(info.clone());

        Ok(info)
    }

    /// Uninstall a pack by ID.
    pub fn uninstall_pack(&mut self, pack_id: &str) -> Result<(), PackError> {
        let idx = self
            .installed
            .iter()
            .position(|p| p.pack.id == pack_id)
            .ok_or_else(|| PackError::NotInstalled(pack_id.to_string()))?;

        let info = &self.installed[idx];
        if let Some(path) = info.install_path.as_ref().filter(|path| path.exists()) {
            std::fs::remove_dir_all(path).map_err(|e| PackError::Io(e.to_string()))?;
        }

        self.installed.remove(idx);
        Ok(())
    }

    /// List all installed packs.
    pub fn list_installed(&self) -> &[PackInfo] {
        &self.installed
    }

    /// Get info for a specific pack.
    pub fn get_pack(&self, pack_id: &str) -> Option<&PackInfo> {
        self.installed.iter().find(|p| p.pack.id == pack_id)
    }

    /// Register all tools from installed packs into a registry.
    pub fn register_pack_tools(&self, registry: &mut ToolRegistry) {
        for info in &self.installed {
            if info.status == PackStatus::Installed {
                for tool in &info.pack.tools {
                    registry.register(tool.clone());
                }
            }
        }
    }

    /// Scan the packs directory for installed packs.
    pub fn scan_installed(&mut self) -> Result<usize, PackError> {
        if !self.packs_dir.exists() {
            std::fs::create_dir_all(&self.packs_dir).map_err(|e| PackError::Io(e.to_string()))?;
            return Ok(0);
        }

        let mut count = 0;
        for entry in std::fs::read_dir(&self.packs_dir).map_err(|e| PackError::Io(e.to_string()))? {
            let entry = entry.map_err(|e| PackError::Io(e.to_string()))?;
            let path = entry.path();
            if path.is_dir() {
                match Self::load_pack(&path) {
                    Ok(pack) => {
                        let info = PackInfo {
                            pack,
                            status: PackStatus::Installed,
                            install_path: Some(path),
                            installed_version: None,
                        };
                        self.installed.push(info);
                        count += 1;
                    }
                    Err(_) => continue,
                }
            }
        }

        Ok(count)
    }
}

/// Pack-related errors.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("pack manifest not found")]
    ManifestNotFound,
    #[error("invalid pack manifest: {0}")]
    InvalidManifest(String),
    #[error("pack already installed: {0}")]
    AlreadyInstalled(String),
    #[error("pack not installed: {0}")]
    NotInstalled(String),
    #[error("I/O error: {0}")]
    Io(String),
}

/// Recursively copy a directory.
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn pack_manager_creates_packs_dir() {
        let dir = tempdir().unwrap();
        let packs_dir = dir.path().join("packs");
        let mut manager = PackManager::new(packs_dir.clone());

        assert!(!packs_dir.exists());
        manager.scan_installed().unwrap();
        assert!(packs_dir.exists());
    }

    #[test]
    fn pack_manager_scans_empty_dir() {
        let dir = tempdir().unwrap();
        let packs_dir = dir.path().join("packs");
        let mut manager = PackManager::new(packs_dir);

        let count = manager.scan_installed().unwrap();
        assert_eq!(count, 0);
        assert!(manager.list_installed().is_empty());
    }
}
