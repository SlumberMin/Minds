//! Tool versioning — manage multiple versions of tools.
//!
//! This module provides version management for tools, including version
//! switching, rollback, and comparison.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::manifest::ToolManifest;

/// A versioned tool entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionedTool {
    /// The tool manifest.
    pub manifest: ToolManifest,
    /// Whether this is the active version.
    pub active: bool,
    /// When this version was created.
    pub created_at: String,
}

/// Version manager for tools.
pub struct VersionManager {
    /// Tools indexed by ID, with multiple versions.
    versions: HashMap<String, Vec<VersionedTool>>,
}

impl VersionManager {
    /// Create a new version manager.
    pub fn new() -> Self {
        Self {
            versions: HashMap::new(),
        }
    }

    /// Register a tool version.
    pub fn register(&mut self, tool: ToolManifest) {
        let id = tool.id.clone();
        let entry = VersionedTool {
            manifest: tool,
            active: true,
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        let versions = self.versions.entry(id.clone()).or_default();

        // Deactivate previous versions
        for v in versions.iter_mut() {
            v.active = false;
        }

        versions.push(entry);
    }

    /// Get the active version of a tool.
    pub fn get_active(&self, id: &str) -> Option<&ToolManifest> {
        self.versions
            .get(id)
            .and_then(|versions| versions.iter().find(|v| v.active).map(|v| &v.manifest))
    }

    /// Get all versions of a tool.
    pub fn get_all_versions(&self, id: &str) -> Option<&Vec<VersionedTool>> {
        self.versions.get(id)
    }

    /// Switch to a specific version.
    pub fn switch_version(&mut self, id: &str, version: &str) -> Result<(), String> {
        let versions = self
            .versions
            .get_mut(id)
            .ok_or_else(|| format!("工具未找到：{id}"))?;

        let mut found = false;
        for v in versions.iter_mut() {
            if v.manifest.version == version {
                v.active = true;
                found = true;
            } else {
                v.active = false;
            }
        }

        if found {
            Ok(())
        } else {
            Err(format!("版本未找到：{version}"))
        }
    }

    /// Rollback to the previous version.
    pub fn rollback(&mut self, id: &str) -> Result<(), String> {
        let versions = self
            .versions
            .get_mut(id)
            .ok_or_else(|| format!("工具未找到：{id}"))?;

        if versions.len() < 2 {
            return Err("只有一个版本，无法回滚".to_string());
        }

        // Find current active and switch to previous
        let current_idx = versions.iter().position(|v| v.active);
        if let Some(idx) = current_idx.filter(|&idx| idx > 0) {
            versions[idx].active = false;
            versions[idx - 1].active = true;
            return Ok(());
        }

        Err("无法回滚到更早的版本".to_string())
    }

    /// List all tool IDs.
    pub fn list_tool_ids(&self) -> Vec<String> {
        self.versions.keys().cloned().collect()
    }
}

impl Default for VersionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, ToolAnnotations, ToolCategory};

    fn make_tool(id: &str, version: &str) -> ToolManifest {
        ToolManifest {
            id: id.into(),
            name: format!("Tool {id}"),
            description: "Test tool".into(),
            version: version.into(),
            category: ToolCategory::Developer,
            pack_id: None,
            input_schema: serde_json::json!({}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: "test".into(),
            },
            platform: vec![],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        }
    }

    #[test]
    fn version_manager_registers_and_retrieves() {
        let mut manager = VersionManager::new();
        manager.register(make_tool("test", "1.0.0"));

        let active = manager.get_active("test").unwrap();
        assert_eq!(active.version, "1.0.0");
    }

    #[test]
    fn version_manager_switches_versions() {
        let mut manager = VersionManager::new();
        manager.register(make_tool("test", "1.0.0"));
        manager.register(make_tool("test", "2.0.0"));

        manager.switch_version("test", "1.0.0").unwrap();
        let active = manager.get_active("test").unwrap();
        assert_eq!(active.version, "1.0.0");
    }
}
