//! Capability registry and policy composer (ADR-0030).
//!
//! Installing a capability is not integrating it. A capability becomes part
//! of the agent's reasoning only after every activation check passed
//! ([`Status::Ready`]); then its policy is composed into:
//!
//! - **Layer 1** ([`compose_policy_layer`]): stable, system-level summary of
//!   every ready capability — when to prefer it, when not to, how it differs.
//! - **Layer 2** ([`task_hints`]): detailed hints only for capabilities whose
//!   triggers match the current task; unrelated ones are never injected.
//!
//! Runtime-independent: no OMP types here. The runtime adapter decides how a
//! layer is delivered (system prompt flag, or the highest-priority mechanism
//! the runtime offers, with the limitation recorded).

use serde::{Deserialize, Serialize};

pub mod catalog;

/// How the capability is delivered to the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mcp,
    Skill,
    Cli,
    App,
}

/// Activation checks; all must pass before a capability is Ready (§3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Check {
    /// The program / server / skill really exists on this machine.
    Installed,
    /// Its tools or commands answer (tool list, `--version`).
    ToolsAvailable,
    /// The runtime can discover / load it (skill list, MCP connect).
    RuntimeLoadable,
    /// One real, read-only capability test succeeded.
    LiveTest,
}

pub const ALL_CHECKS: [Check; 4] = [
    Check::Installed,
    Check::ToolsAvailable,
    Check::RuntimeLoadable,
    Check::LiveTest,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Status {
    /// Catalog only. Unlike Disabled there is no installation to re-enable.
    NotInstalled,
    /// This build has no applicable runtime verification for the capability.
    Unsupported { reason: String },
    /// Manifest saved; not yet verified.
    Installed,
    /// Some checks passed.
    Verifying { passed: Vec<Check> },
    /// Every check passed: the agent may rely on it.
    Ready,
    /// A check failed; the reason is shown to the user, never to the model.
    Failed { check: Check, reason: String },
    /// The user turned it off. Never re-enabled automatically (§4).
    Disabled,
}

/// System-level knowledge of a capability (§1 Layer 1 / §2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// What it solves, one line.
    pub summary: String,
    /// When to prefer it over alternatives.
    pub prefer_when: Vec<String>,
    /// When not to use it.
    pub avoid_when: Vec<String>,
    /// How it differs from neighbouring tools.
    pub distinct_from: Vec<String>,
    /// How to call it correctly.
    pub usage: Vec<String>,
    /// What to do when it fails.
    pub fallback: Vec<String>,
    /// Actions that need explicit user consent (still enforced by `decide`).
    pub consent: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// Stable id, `^[a-z0-9-]+$`.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Lower-cased keywords that select Layer 2 hints for a task.
    pub triggers: Vec<String>,
    /// The tool / skill / command names the UI shows while it is used (§5).
    pub tool_names: Vec<String>,
    pub policy: Policy,
    /// The user installed it explicitly: preferred over uninstalled candidates.
    #[serde(default)]
    pub user_installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub manifest: Manifest,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    InvalidId(String),
    Unknown(String),
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidId(id) => write!(f, "invalid capability id: {id}"),
            Self::Unknown(id) => write!(f, "unknown capability: {id}"),
        }
    }
}

impl std::error::Error for RegistryError {}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Strip characters that could close our tags or forge structure; manifest
/// text is third-party data and must not rewrite the system layer.
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '<' | '>' | '\r'))
        .map(|c| if c == '\n' { ' ' } else { c })
        .take(300)
        .collect::<String>()
        .trim()
        .to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    #[serde(deserialize_with = "load_entries")]
    entries: Vec<Entry>,
}

// Old builds marked OpenUI Ready without running it. Downgrade on read, so
// even the first session after an upgrade cannot receive those stale hints.
fn load_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Entry>, D::Error> {
    let mut entries = Vec::<Entry>::deserialize(d)?;
    for entry in &mut entries {
        if entry.status != Status::Disabled
            && let Some(status) = catalog::unsupported(&entry.manifest.id)
        {
            entry.status = status;
        }
    }
    Ok(entries)
}

impl Registry {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.manifest.id == id)
    }

    /// Missing catalog items and explicit user preferences are different.
    pub fn with_catalog(&self) -> Vec<Entry> {
        let mut out = self.entries.clone();
        for manifest in catalog::builtin() {
            let unsupported = catalog::unsupported(&manifest.id);
            if let Some(entry) = out.iter_mut().find(|e| e.manifest.id == manifest.id) {
                if let Some(status) = unsupported {
                    entry.status = status;
                }
            } else {
                out.push(Entry {
                    manifest,
                    status: unsupported.unwrap_or(Status::NotInstalled),
                });
            }
        }
        out
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut Entry, RegistryError> {
        self.entries
            .iter_mut()
            .find(|e| e.manifest.id == id)
            .ok_or_else(|| RegistryError::Unknown(id.into()))
    }

    /// Save a manifest (§3 step 1). A re-install keeps a user's `Disabled`.
    pub fn install(&mut self, manifest: Manifest) -> Result<(), RegistryError> {
        if !valid_id(&manifest.id) {
            return Err(RegistryError::InvalidId(manifest.id));
        }
        let status = catalog::unsupported(&manifest.id).unwrap_or(Status::Installed);
        match self.get_mut(&manifest.id) {
            Ok(entry) => {
                entry.manifest = manifest;
                if entry.status != Status::Disabled {
                    entry.status = status;
                }
            }
            Err(_) => self.entries.push(Entry { manifest, status }),
        }
        Ok(())
    }

    /// Record one activation check. Ready only when all have passed;
    /// a disabled capability stays disabled.
    pub fn record(
        &mut self,
        id: &str,
        check: Check,
        result: Result<(), String>,
    ) -> Result<&Status, RegistryError> {
        let entry = self.get_mut(id)?;
        if matches!(
            entry.status,
            Status::Disabled | Status::Unsupported { .. } | Status::NotInstalled
        ) {
            return Ok(&entry.status);
        }
        entry.status = match (result, &entry.status) {
            (Err(reason), _) => Status::Failed { check, reason },
            (Ok(()), Status::Verifying { passed }) => {
                let mut passed = passed.clone();
                if !passed.contains(&check) {
                    passed.push(check);
                }
                if ALL_CHECKS.iter().all(|c| passed.contains(c)) {
                    Status::Ready
                } else {
                    Status::Verifying { passed }
                }
            }
            (Ok(()), Status::Ready) => Status::Ready,
            (Ok(()), _) => Status::Verifying {
                passed: vec![check],
            },
        };
        Ok(&entry.status)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), RegistryError> {
        let entry = self.get_mut(id)?;
        entry.status = if enabled {
            // Re-enabling needs re-verification; never jump straight to Ready.
            catalog::unsupported(id).unwrap_or(Status::Installed)
        } else {
            Status::Disabled
        };
        Ok(())
    }

    /// Ready capabilities, user-installed first, then by id (stable output).
    pub fn ready(&self) -> Vec<&Manifest> {
        let mut out: Vec<&Manifest> = self
            .entries
            .iter()
            .filter(|e| e.status == Status::Ready)
            .map(|e| &e.manifest)
            .collect();
        out.sort_by(|a, b| {
            b.user_installed
                .cmp(&a.user_installed)
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }
}

/// Layer 1: the stable capability policy for the system prompt. Empty when
/// nothing is ready, so an install-free session is byte-identical to before.
pub fn compose_policy_layer(registry: &Registry) -> String {
    let ready = registry.ready();
    if ready.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "# 已启用的能力\n\n以下能力已由用户安装并通过验证，适用时优先使用，不要假装自己能直接完成这些事，也不要默认退回其他工具。不适用时不要强行调用。高风险操作仍需用户确认。\n",
    );
    for m in ready {
        out.push_str(&format!(
            "\n## {}（{}）\n- 用途：{}\n",
            clean(&m.name),
            clean(&m.id),
            clean(&m.policy.summary)
        ));
        for (label, items) in [
            ("优先使用", &m.policy.prefer_when),
            ("不要使用", &m.policy.avoid_when),
            ("需用户确认", &m.policy.consent),
        ] {
            if !items.is_empty() {
                let joined: Vec<String> = items.iter().map(|s| clean(s)).collect();
                out.push_str(&format!("- {label}：{}\n", joined.join("；")));
            }
        }
    }
    out
}

fn matches(m: &Manifest, prompt_lower: &str) -> bool {
    m.triggers
        .iter()
        .any(|t| !t.is_empty() && prompt_lower.contains(&t.to_lowercase()))
}

/// Layer 2: detailed hints only for ready capabilities the task triggers.
/// Returns the matched ids too, so the UI can explain what was injected.
pub fn task_hints(registry: &Registry, prompt: &str) -> (String, Vec<String>) {
    let lower = prompt.to_lowercase();
    let hit: Vec<&Manifest> = registry
        .ready()
        .into_iter()
        .filter(|m| matches(m, &lower))
        .collect();
    if hit.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut out = String::from("<minds-capability-hints source=\"host\" trust=\"host\">\n");
    for m in &hit {
        out.push_str(&format!(
            "[{}] {}\n",
            clean(&m.id),
            clean(&m.policy.summary)
        ));
        for (label, items) in [
            ("区别", &m.policy.distinct_from),
            ("调用方式", &m.policy.usage),
            ("失败时", &m.policy.fallback),
        ] {
            for s in items {
                out.push_str(&format!("- {label}：{}\n", clean(s)));
            }
        }
    }
    out.push_str("</minds-capability-hints>");
    (out, hit.iter().map(|m| m.id.clone()).collect())
}

#[cfg(test)]
mod tests;
