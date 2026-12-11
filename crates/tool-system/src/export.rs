//! Tool export and import — serialize/deserialize tool configurations.
//!
//! This module provides the ability to export tool manifests and configurations
//! to portable formats (JSON, YAML) for sharing, backup, or migration.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::manifest::ToolManifest;
use crate::permission::ToolRule;
use crate::recipe::Recipe;

/// A portable tool configuration bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolBundle {
    /// Bundle format version.
    pub version: String,
    /// Exported tools.
    pub tools: Vec<ToolManifest>,
    /// Permission rules.
    #[serde(default)]
    pub permissions: Vec<ToolRule>,
    /// Recipes.
    #[serde(default)]
    pub recipes: Vec<Recipe>,
}

impl ToolBundle {
    /// Create a new empty bundle.
    pub fn new() -> Self {
        Self {
            version: "1.0.0".into(),
            tools: Vec::new(),
            permissions: Vec::new(),
            recipes: Vec::new(),
        }
    }

    /// Export to JSON string.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("JSON 序列化失败：{e}"))
    }

    /// Export to YAML string.
    pub fn to_yaml(&self) -> Result<String, String> {
        serde_yml::to_string(self).map_err(|e| format!("YAML 序列化失败：{e}"))
    }

    /// Import from JSON string.
    pub fn from_json(content: &str) -> Result<Self, String> {
        serde_json::from_str(content).map_err(|e| format!("JSON 解析失败：{e}"))
    }

    /// Import from YAML string.
    pub fn from_yaml(content: &str) -> Result<Self, String> {
        serde_yml::from_str(content).map_err(|e| format!("YAML 解析失败：{e}"))
    }

    /// Save to a file (format determined by extension).
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("json");

        let content = match ext {
            "yaml" | "yml" => self.to_yaml()?,
            _ => self.to_json()?,
        };

        std::fs::write(path, content).map_err(|e| format!("写入文件失败：{e}"))
    }

    /// Load from a file (format determined by extension).
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path).map_err(|e| format!("读取文件失败：{e}"))?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("json");

        match ext {
            "yaml" | "yml" => Self::from_yaml(&content),
            _ => Self::from_json(&content),
        }
    }
}

impl Default for ToolBundle {
    fn default() -> Self {
        Self::new()
    }
}

/// Export selected tools to a bundle.
pub fn export_tools(
    tools: &[ToolManifest],
    permissions: &[ToolRule],
    recipes: &[Recipe],
) -> ToolBundle {
    ToolBundle {
        version: "1.0.0".into(),
        tools: tools.to_vec(),
        permissions: permissions.to_vec(),
        recipes: recipes.to_vec(),
    }
}

/// Generate a shareable link (mock — would integrate with a registry).
pub fn generate_share_link(bundle: &ToolBundle) -> String {
    // In a real implementation, this would upload to a registry and return a URL.
    // For now, we generate a data URI with the bundle content.
    let json = bundle.to_json().unwrap_or_default();
    let encoded = base64_encode(json.as_bytes());
    format!("minds://tool-bundle/{}", encoded)
}

fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    let mut i = 0;

    while i < data.len() {
        let b0 = data[i] as usize;
        let b1 = data.get(i + 1).copied().unwrap_or(0) as usize;
        let b2 = data.get(i + 2).copied().unwrap_or(0) as usize;

        result.push(CHARS[b0 >> 2] as char);
        result.push(CHARS[((b0 & 0x03) << 4) | (b1 >> 4)] as char);

        if i + 1 < data.len() {
            result.push(CHARS[((b1 & 0x0f) << 2) | (b2 >> 6)] as char);
        } else {
            result.push('=');
        }

        if i + 2 < data.len() {
            result.push(CHARS[b2 & 0x3f] as char);
        } else {
            result.push('=');
        }

        i += 3;
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_bundle_roundtrip_json() {
        let bundle = ToolBundle {
            version: "1.0.0".into(),
            tools: vec![],
            permissions: vec![],
            recipes: vec![],
        };

        let json = bundle.to_json().unwrap();
        let loaded = ToolBundle::from_json(&json).unwrap();
        assert_eq!(loaded.version, "1.0.0");
    }

    #[test]
    fn base64_encode_works() {
        let encoded = base64_encode(b"hello");
        assert_eq!(encoded, "aGVsbG8=");
    }
}
