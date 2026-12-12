//! MCP security hardening: tool whitelist and environment variable filtering.
//!
//! Goose's security model inspired these two controls:
//!
//! - **Tool whitelist**: restrict which MCP tools are visible to the agent.
//!   When a whitelist is configured, only tools whose names match an entry are
//!   passed through; everything else is silently dropped. An empty whitelist
//!   means "allow all" — the feature is opt-in.
//!
//! - **Environment variable blacklist**: strip env vars whose names match
//!   known secret patterns before they reach an MCP server process. Prevents
//!   a misconfigured server from inheriting API keys the user never intended
//!   to share.
//!
//! Both filters are intended for the boundary where Minds hands MCP config
//! to OMP; they do not modify the user's `mcp.json` on disk.
//!
//! Wiring status: the process-environment half is live — the OMP child
//! process itself is launched with a filtered environment (see
//! `inject_provider_env_vars` in lib.rs), so MCP servers OMP spawns do not
//! inherit ambient secrets the config never referenced. The config-map
//! half (`sanitize_server_entry`) is still not applied at launch: OMP reads
//! `mcp.json` itself, and filtering it would drop env vars the user wrote
//! there precisely so their server receives them.

use serde_json::{Map, Value};

/// Names that look like secrets. Matched case-insensitively against env var
/// names; a var is dropped when any pattern is a substring of its name.
///
/// The list favours false positives over false negatives: an MCP server that
/// needs `NODE_ENV` will still get it, but one that accidentally inherits
/// `AWS_SECRET_ACCESS_KEY` will not.
const SECRET_PATTERNS: &[&str] = &[
    "SECRET",
    "PASSWORD",
    "PASSPHRASE",
    "PRIVATE_KEY",
    "PRIVATEKEY",
    "ACCESS_KEY",
    "API_KEY",
    "APIKEY",
    "TOKEN",
    "CREDENTIAL",
    "AUTH",
];

/// Filter an env map, dropping entries whose names match a secret pattern.
///
/// Returns the filtered map and the list of dropped key names, so the caller
/// can log or surface what was removed.
pub fn filter_env_vars(env: &Map<String, Value>) -> (Map<String, Value>, Vec<String>) {
    let mut kept = Map::new();
    let mut dropped = Vec::new();
    for (key, value) in env {
        if is_secret_name(key) {
            dropped.push(key.clone());
        } else {
            kept.insert(key.clone(), value.clone());
        }
    }
    (kept, dropped)
}

/// Whether an env var name looks like it holds a secret.
pub(crate) fn is_secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_PATTERNS
        .iter()
        .any(|pattern| upper.contains(pattern))
}

/// Filter the tools exposed to the agent.
///
/// `tools` is the full list from an MCP server; `whitelist` is the configured
/// allow-list. When the whitelist is empty, all tools pass through unchanged.
/// Otherwise only tools whose name appears in the whitelist survive.
pub fn filter_tools(tools: Vec<String>, whitelist: &[String]) -> Vec<String> {
    if whitelist.is_empty() {
        return tools;
    }
    tools
        .into_iter()
        .filter(|name| whitelist.iter().any(|allowed| allowed == name))
        .collect()
}

/// Apply security filters to a single MCP server entry in the config document.
///
/// Strips secret-shaped env vars from the server's `env` map. Does not modify
/// the tool list here — tool filtering happens at the point where OMP lists
/// available tools, because the tool set is dynamic and arrives over RPC.
pub fn sanitize_server_entry(entry: &mut Map<String, Value>) -> Vec<String> {
    let Some(env_value) = entry.get_mut("env") else {
        return Vec::new();
    };
    let Some(env_map) = env_value.as_object_mut() else {
        return Vec::new();
    };
    let (filtered, dropped) = filter_env_vars(env_map);
    *env_map = filtered;
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_names_are_detected() {
        assert!(is_secret_name("AWS_SECRET_ACCESS_KEY"));
        assert!(is_secret_name("GITHUB_TOKEN"));
        assert!(is_secret_name("api_key"));
        assert!(is_secret_name("MY_DB_PASSWORD"));
        assert!(is_secret_name("OPENAI_AUTH_TOKEN"));
        assert!(!is_secret_name("NODE_ENV"));
        assert!(!is_secret_name("HOME"));
        assert!(!is_secret_name("PATH"));
    }

    #[test]
    fn filter_env_drops_secrets_and_keeps_the_rest() {
        let mut env = Map::new();
        env.insert("NODE_ENV".into(), Value::String("production".into()));
        env.insert("API_KEY".into(), Value::String("sk-123".into()));
        env.insert("HOME".into(), Value::String("/home/user".into()));
        env.insert("GITHUB_TOKEN".into(), Value::String("ghp_abc".into()));

        let (kept, dropped) = filter_env_vars(&env);
        assert_eq!(kept.len(), 2);
        assert!(kept.contains_key("NODE_ENV"));
        assert!(kept.contains_key("HOME"));
        assert_eq!(dropped, vec!["API_KEY", "GITHUB_TOKEN"]);
    }

    #[test]
    fn empty_whitelist_passes_all_tools_through() {
        let tools = vec!["bash".into(), "read".into(), "write".into()];
        let filtered = filter_tools(tools.clone(), &[]);
        assert_eq!(filtered, tools);
    }

    #[test]
    fn whitelist_restricts_to_listed_tools() {
        let tools = vec!["bash".into(), "read".into(), "write".into()];
        let whitelist = vec!["bash".into(), "read".into()];
        let filtered = filter_tools(tools, &whitelist);
        let expected: Vec<String> = vec!["bash".into(), "read".into()];
        assert_eq!(filtered, expected);
    }

    #[test]
    fn sanitize_strips_secrets_from_server_env() {
        let mut entry = Map::new();
        let mut env = Map::new();
        env.insert("API_KEY".into(), Value::String("secret".into()));
        env.insert("NODE_ENV".into(), Value::String("test".into()));
        entry.insert("env".into(), Value::Object(env));
        entry.insert("command".into(), Value::String("node".into()));

        let dropped = sanitize_server_entry(&mut entry);
        assert_eq!(dropped, vec!["API_KEY"]);

        let final_env = entry.get("env").unwrap().as_object().unwrap();
        assert!(!final_env.contains_key("API_KEY"));
        assert!(final_env.contains_key("NODE_ENV"));
    }

    #[test]
    fn sanitize_handles_missing_env_gracefully() {
        let mut entry = Map::new();
        entry.insert("command".into(), Value::String("node".into()));
        let dropped = sanitize_server_entry(&mut entry);
        assert!(dropped.is_empty());
    }
}
