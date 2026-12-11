//! Tool registry — discovery, lookup, and grouping.
//!
//! The registry is the single source of truth for which tools exist. It supports
//! lookup by id, fuzzy search, category listing, and group expansion. The
//! registry itself does not enforce permissions — that is the permission
//! manager's job (see `permission.rs`).

use std::collections::HashMap;

use crate::manifest::{Platform, ToolCategory, ToolId, ToolManifest, ToolPack};

/// The current host platform, detected at compile time.
pub fn current_platform() -> Platform {
    if cfg!(windows) {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOS
    } else {
        Platform::Linux
    }
}

/// Context for filtering available tools (platform, permissions, etc.).
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub platform: Platform,
    /// Tool ids explicitly disabled by the user.
    pub disabled: Vec<ToolId>,
}

impl Default for ToolContext {
    fn default() -> Self {
        Self {
            platform: current_platform(),
            disabled: Vec::new(),
        }
    }
}

/// Named groups of tool ids, for batch operations and policy shorthands.
///
/// Inspired by OpenClaw's `group:fs`, `group:runtime` pattern. A group expands
/// to its member tool ids, so a permission rule for `group:git` applies to
/// every git tool without listing them individually.
pub type ToolGroups = HashMap<String, Vec<ToolId>>;

/// The central registry of all known tools.
pub struct ToolRegistry {
    tools: HashMap<ToolId, ToolManifest>,
    packs: HashMap<String, ToolPack>,
    groups: ToolGroups,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
            packs: HashMap::new(),
            groups: default_groups(),
        }
    }

    /// Register a single tool. Replaces any existing tool with the same id.
    pub fn register(&mut self, tool: ToolManifest) {
        self.tools.insert(tool.id.clone(), tool);
    }

    /// Register all tools from a pack.
    pub fn register_pack(&mut self, pack: ToolPack) {
        for tool in &pack.tools {
            self.tools.insert(tool.id.clone(), tool.clone());
        }
        self.packs.insert(pack.id.clone(), pack);
    }

    /// Look up a tool by id.
    pub fn get(&self, id: &str) -> Option<&ToolManifest> {
        self.tools.get(id)
    }

    /// All registered tools, sorted by id for deterministic output.
    pub fn all(&self) -> Vec<&ToolManifest> {
        let mut tools: Vec<_> = self.tools.values().collect();
        tools.sort_by(|a, b| a.id.cmp(&b.id));
        tools
    }

    /// Tools filtered by category.
    pub fn list_by_category(&self, category: ToolCategory) -> Vec<&ToolManifest> {
        let mut tools: Vec<_> = self
            .tools
            .values()
            .filter(|t| t.category == category)
            .collect();
        tools.sort_by(|a, b| a.id.cmp(&b.id));
        tools
    }

    /// Fuzzy search across tool id, name, and description.
    ///
    /// Case-insensitive substring match. Good enough for the initial
    /// implementation; a proper full-text search can replace this later.
    pub fn search(&self, query: &str) -> Vec<&ToolManifest> {
        let query_lower = query.to_lowercase();
        let mut matches: Vec<_> = self
            .tools
            .values()
            .filter(|tool| {
                tool.id.to_lowercase().contains(&query_lower)
                    || tool.name.to_lowercase().contains(&query_lower)
                    || tool.description.to_lowercase().contains(&query_lower)
            })
            .collect();
        matches.sort_by(|a, b| a.id.cmp(&b.id));
        matches
    }

    /// Tools available for the given context (platform-compatible, not disabled).
    pub fn available(&self, ctx: &ToolContext) -> Vec<&ToolManifest> {
        let mut tools: Vec<_> = self
            .tools
            .values()
            .filter(|tool| tool.supports_platform(ctx.platform) && !ctx.disabled.contains(&tool.id))
            .collect();
        tools.sort_by(|a, b| a.id.cmp(&b.id));
        tools
    }

    /// Expand a group name to its member tool ids.
    ///
    /// Returns `None` if the group is unknown. An empty group returns `Some([])`.
    pub fn expand_group(&self, group: &str) -> Option<Vec<&ToolManifest>> {
        let ids = self.groups.get(group)?;
        let tools: Vec<_> = ids.iter().filter_map(|id| self.tools.get(id)).collect();
        Some(tools)
    }

    /// All known group names.
    pub fn group_names(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.groups.keys().map(|s| s.as_str()).collect();
        names.sort();
        names
    }

    /// Add or replace a custom group.
    pub fn set_group(&mut self, name: String, members: Vec<ToolId>) {
        self.groups.insert(name, members);
    }

    /// Number of registered tools.
    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    /// Get a registered pack by id.
    pub fn get_pack(&self, id: &str) -> Option<&ToolPack> {
        self.packs.get(id)
    }

    /// All registered packs.
    pub fn packs(&self) -> Vec<&ToolPack> {
        let mut packs: Vec<_> = self.packs.values().collect();
        packs.sort_by(|a, b| a.id.cmp(&b.id));
        packs
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Default tool groups for the built-in tool packs.
fn default_groups() -> ToolGroups {
    let mut groups = HashMap::new();

    groups.insert(
        "group:desktop-capture".into(),
        vec![
            "screenshot".into(),
            "capture_window".into(),
            "capture_region".into(),
        ],
    );
    groups.insert(
        "group:desktop-window".into(),
        vec![
            "list_windows".into(),
            "get_active_window".into(),
            "get_window_bounds".into(),
            "get_display_info".into(),
        ],
    );
    groups.insert(
        "group:git".into(),
        vec![
            "git_status".into(),
            "git_diff".into(),
            "git_log".into(),
            "git_branch_list".into(),
        ],
    );
    groups.insert(
        "group:search".into(),
        vec![
            "find_files".into(),
            "search_code".into(),
            "search_text".into(),
        ],
    );
    groups.insert(
        "group:build".into(),
        vec![
            "run_build".into(),
            "run_tests".into(),
            "run_lint".into(),
            "check_types".into(),
        ],
    );
    groups.insert(
        "group:system-info".into(),
        vec![
            "system_info".into(),
            "cpu_usage".into(),
            "memory_usage".into(),
            "disk_usage".into(),
        ],
    );
    groups.insert(
        "group:file".into(),
        vec![
            "file_info".into(),
            "file_copy".into(),
            "file_move".into(),
            "file_hash".into(),
        ],
    );
    groups.insert(
        "group:image".into(),
        vec![
            "image_info".into(),
            "image_resize".into(),
            "image_convert".into(),
            "image_crop".into(),
        ],
    );

    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory};
    use serde_json::json;

    fn make_tool(id: &str, category: ToolCategory) -> ToolManifest {
        ToolManifest {
            id: id.into(),
            name: id.into(),
            description: format!("{id} tool"),
            version: "0.1.0".into(),
            category,
            pack_id: None,
            input_schema: json!({"type": "object"}),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: id.into(),
            },
            platform: vec![Platform::Windows],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        }
    }

    #[test]
    fn register_and_get() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("screenshot", ToolCategory::Desktop));
        assert!(registry.get("screenshot").is_some());
        assert!(registry.get("nonexistent").is_none());
    }

    #[test]
    fn search_matches_id_name_description() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("screenshot", ToolCategory::Desktop));
        registry.register(make_tool("git_status", ToolCategory::Developer));

        assert_eq!(registry.search("screenshot").len(), 1);
        assert_eq!(registry.search("git").len(), 1);
        // "tool" appears in every description
        assert_eq!(registry.search("tool").len(), 2);
    }

    #[test]
    fn search_is_case_insensitive() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("Screenshot", ToolCategory::Desktop));
        assert_eq!(registry.search("screenshot").len(), 1);
        assert_eq!(registry.search("SCREENSHOT").len(), 1);
    }

    #[test]
    fn list_by_category_filters() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("screenshot", ToolCategory::Desktop));
        registry.register(make_tool("git_status", ToolCategory::Developer));
        registry.register(make_tool("capture_window", ToolCategory::Desktop));

        let desktop = registry.list_by_category(ToolCategory::Desktop);
        assert_eq!(desktop.len(), 2);
        let dev = registry.list_by_category(ToolCategory::Developer);
        assert_eq!(dev.len(), 1);
    }

    #[test]
    fn available_filters_by_platform() {
        let mut registry = ToolRegistry::new();
        let mut tool = make_tool("win_only", ToolCategory::Desktop);
        tool.platform = vec![Platform::Windows];
        registry.register(tool);

        let ctx_win = ToolContext {
            platform: Platform::Windows,
            disabled: vec![],
        };
        assert_eq!(registry.available(&ctx_win).len(), 1);

        let ctx_linux = ToolContext {
            platform: Platform::Linux,
            disabled: vec![],
        };
        assert_eq!(registry.available(&ctx_linux).len(), 0);
    }

    #[test]
    fn available_excludes_disabled() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("screenshot", ToolCategory::Desktop));
        registry.register(make_tool("git_status", ToolCategory::Developer));

        let ctx = ToolContext {
            platform: Platform::Windows,
            disabled: vec!["screenshot".into()],
        };
        let available = registry.available(&ctx);
        assert_eq!(available.len(), 1);
        assert_eq!(available[0].id, "git_status");
    }

    #[test]
    fn expand_group_returns_members() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("screenshot", ToolCategory::Desktop));
        registry.register(make_tool("capture_window", ToolCategory::Desktop));

        let members = registry.expand_group("group:desktop-capture").unwrap();
        assert_eq!(members.len(), 2);
    }

    #[test]
    fn expand_unknown_group_returns_none() {
        let registry = ToolRegistry::new();
        assert!(registry.expand_group("group:nonexistent").is_none());
    }

    #[test]
    fn all_returns_sorted() {
        let mut registry = ToolRegistry::new();
        registry.register(make_tool("zebra", ToolCategory::Desktop));
        registry.register(make_tool("alpha", ToolCategory::Desktop));
        registry.register(make_tool("middle", ToolCategory::Desktop));

        let all = registry.all();
        assert_eq!(all[0].id, "alpha");
        assert_eq!(all[1].id, "middle");
        assert_eq!(all[2].id, "zebra");
    }
}
