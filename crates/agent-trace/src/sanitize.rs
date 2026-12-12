//! Secret redaction for trace payloads.
//!
//! Tool inputs and outputs routinely carry credentials: API keys in headers,
//! tokens in URLs, passwords in commands. Traces are diagnostics, and a
//! diagnostic that leaks the user's keys is worse than no diagnostic at all,
//! so everything passes through here before it reaches SQLite or the UI.
//!
//! Two layers: key-based (a JSON field whose *name* looks secret gets its
//! value replaced) and pattern-based (common token shapes inside strings —
//! `sk-…`, bearer tokens, `key=value` pairs — are masked where they appear).
//! Neither layer tries to be a general secret scanner; it would still miss
//! an unusual format, but it covers every format this app itself produces.

use serde_json::Value;

/// Replacement text. Deliberately loud: a redacted trace should look
/// redacted, not silently shortened.
pub const REDACTED: &str = "[已脱敏]";

/// Field-name fragments (lowercase) whose values are always replaced.
const SECRET_KEY_FRAGMENTS: &[&str] = &[
    "api_key",
    "apikey",
    "api-key",
    "token",
    "secret",
    "password",
    "passwd",
    "credential",
    "authorization",
    "auth_token",
    "access_key",
    "private_key",
    "cookie",
];

/// Value prefixes that mark a well-known token shape.
const SECRET_VALUE_PREFIXES: &[&str] = &["sk-", "sk_", "ghp_", "github_pat_", "xoxb-", "AKIA"];

fn key_is_secret(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SECRET_KEY_FRAGMENTS
        .iter()
        .any(|fragment| lower.contains(fragment))
}

/// Redact secrets from a JSON value in place, recursively.
pub fn sanitize_value(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, entry) in map.iter_mut() {
                let replacement = if key_is_secret(key) {
                    Value::String(REDACTED.to_owned())
                } else {
                    sanitize_string_value(entry);
                    entry.clone()
                };
                *entry = replacement;
            }
        }
        Value::Array(items) => {
            for item in items {
                sanitize_value(item);
            }
        }
        Value::String(text) => {
            *text = sanitize_text(text);
        }
        _ => {}
    }
}

fn sanitize_string_value(value: &mut Value) {
    match value {
        Value::String(text) => *text = sanitize_text(text),
        Value::Object(_) | Value::Array(_) => sanitize_value(value),
        _ => {}
    }
}

/// Redact secrets inside one free-text string.
///
/// Handles `key=value` / `key: value` pairs with secret-looking names,
/// `Authorization: Bearer …` headers, and well-known token prefixes.
pub fn sanitize_text(text: &str) -> String {
    let mut result = String::with_capacity(text.len());

    // Bearer tokens in headers or prose.
    let lowered = text.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(found) = lowered[cursor..].find("bearer ") {
        let start = cursor + found;
        let token_start = start + "bearer ".len();
        let token_end = text[token_start..]
            .find(|ch: char| ch.is_whitespace() || ch == '"' || ch == '\'')
            .map(|offset| token_start + offset)
            .unwrap_or(text.len());
        result.push_str(&text[cursor..token_start]);
        result.push_str(REDACTED);
        cursor = token_end;
    }
    result.push_str(&text[cursor..]);

    // `name=value` and `name: value` pairs (headers, env dumps, CLI flags).
    // Scan left to right: after a masked value, keep scanning the remainder
    // so a second pair later in the same text is covered too.
    let mut masked = String::with_capacity(result.len());
    let mut rest = result.as_str();
    loop {
        let Some(sep_offset) = rest.find(['=', ':']) else {
            masked.push_str(rest);
            break;
        };
        let name = &rest[..sep_offset];
        if !key_is_secret(name.trim()) {
            let cut = sep_offset + 1;
            masked.push_str(&rest[..cut]);
            rest = &rest[cut..];
            continue;
        }
        let value_start =
            sep_offset + 1 + usize::from(rest.as_bytes().get(sep_offset + 1) == Some(&b' '));
        let value_end = rest[value_start..]
            .find(|ch: char| ch.is_whitespace() || ch == ';' || ch == ',')
            .map(|offset| value_start + offset)
            .unwrap_or(rest.len());
        masked.push_str(&rest[..value_start]);
        masked.push_str(REDACTED);
        rest = &rest[value_end..];
    }
    result = masked;

    // Bare well-known token shapes anywhere in the text. Every match, not
    // just the first: a second key in the same output is still a key.
    for prefix in SECRET_VALUE_PREFIXES {
        let mut search_from = 0usize;
        while let Some(found) = result[search_from..].find(prefix) {
            let start = search_from + found;
            let end = result[start..]
                .find(|ch: char| ch.is_whitespace() || ch == '"' || ch == '\'')
                .map(|offset| start + offset)
                .unwrap_or(result.len());
            result.replace_range(start..end, REDACTED);
            search_from = start + REDACTED.len();
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_named_fields_are_replaced() {
        let mut value = serde_json::json!({
            "api_key": "sk-live-123",
            "nested": {"Authorization": "Bearer abc", "count": 3},
            "items": [{"password": "hunter2"}, {"note": "公开"}],
        });
        sanitize_value(&mut value);
        let rendered = value.to_string();
        assert!(!rendered.contains("sk-live-123"), "{rendered}");
        assert!(!rendered.contains("hunter2"), "{rendered}");
        assert!(rendered.contains(REDACTED), "{rendered}");
        assert!(rendered.contains("公开"), "{rendered}");
        assert_eq!(value["nested"]["count"], 3);
    }

    #[test]
    fn bearer_and_assignment_secrets_are_masked_in_text() {
        let text = sanitize_text("Authorization: Bearer abc.def.ghi token=sekrit123 done");
        assert!(!text.contains("abc.def.ghi"), "{text}");
        assert!(!text.contains("sekrit123"), "{text}");
        assert!(text.contains("done"), "{text}");
    }

    #[test]
    fn known_token_prefixes_are_masked() {
        let text = sanitize_text("key is sk-proj-abcdef0123456789 end");
        assert!(!text.contains("sk-proj-abcdef0123456789"), "{text}");
        assert!(text.contains(REDACTED), "{text}");
    }

    #[test]
    fn ordinary_text_is_unchanged() {
        let original = "构建通过，12 个测试全部通过，没有发现问题。";
        assert_eq!(sanitize_text(original), original);
        let mut value = serde_json::json!({"command": "cargo test --workspace"});
        let before = value.clone();
        sanitize_value(&mut value);
        assert_eq!(value, before);
    }
}
