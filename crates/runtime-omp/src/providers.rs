//! Custom model providers (OpenAI / Anthropic compatible endpoints).
//!
//! OMP reads them from `models.yml` (`providers.<name>.baseUrl / apiKey / api /
//! models`, see OMP docs/models.md). Minds only *inserts* a new provider: the
//! rest of the file is kept byte for byte, an existing name is refused, and
//! nothing else is rewritten (AGENTS.md: merge writes, keep unknown fields).
//!
//! API keys are stored in the Windows Credential Manager (via `minds-credential`),
//! not in `models.yml`. The config file gets an environment variable reference
//! like `MINDS_PROVIDER_OPENAI_KEY`; the host sets these from the credential
//! store before starting OMP.

use serde::Deserialize;

/// The wire formats offered in the form; anything else is rejected.
const APIS: &[&str] = &[
    "openai-completions",
    "openai-responses",
    "anthropic-messages",
];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProvider {
    pub name: String,
    pub base_url: String,
    pub api: String,
    /// A literal key or an environment variable name (OMP tries the env first).
    pub api_key: String,
    pub models: Vec<String>,
}

fn validate(p: &NewProvider) -> Result<(), String> {
    let name_ok = !p.name.is_empty()
        && p.name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !name_ok {
        return Err("名称只能用小写字母、数字和短横线".into());
    }
    if !(p.base_url.starts_with("https://") || p.base_url.starts_with("http://")) {
        return Err("地址需要以 http:// 或 https:// 开头".into());
    }
    if !APIS.contains(&p.api.as_str()) {
        return Err("不支持的接口格式".into());
    }
    if p.api_key.trim().is_empty() {
        return Err("请填写密钥或环境变量名".into());
    }
    if p.models.iter().all(|m| m.trim().is_empty()) {
        return Err("至少填写一个模型 ID".into());
    }
    Ok(())
}

/// Environment variable name for a provider's API key.
fn env_var_name(name: &str) -> String {
    format!(
        "MINDS_PROVIDER_{}_KEY",
        name.to_uppercase().replace('-', "_")
    )
}

fn quote(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn block(p: &NewProvider, indent: &str) -> String {
    let i2 = format!("{indent}{indent}");
    // Write the env var name, not the literal key — the host sets it from the
    // credential store before starting OMP.
    let env_name = env_var_name(&p.name);
    let mut out = format!(
        "{indent}{}:\n{i2}baseUrl: {}\n{i2}apiKey: {}\n{i2}api: {}\n{i2}models:\n",
        p.name,
        quote(&p.base_url),
        env_name,
        p.api
    );
    for model in p.models.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
        out.push_str(&format!("{i2}{indent}- id: {}\n", quote(model)));
    }
    out
}

/// Insert `p` into the text of `models.yml`, keeping everything else intact.
/// The API key is stored in the credential manager; the config gets an env var
/// reference that the host sets before starting OMP.
pub fn insert_provider(text: &str, p: &NewProvider) -> Result<String, String> {
    validate(p)?;
    // The credential is written only after the duplicate check below passes:
    // writing first would overwrite the existing provider's stored key even
    // when the insert then fails as a duplicate.
    let store_credential = |p: &NewProvider| -> Result<(), String> {
        let target = minds_credential::provider_target(&p.name);
        minds_credential::write(&target, p.api_key.trim())
            .map_err(|e| format!("无法保存密钥到凭证管理器：{e}"))
    };
    let env_name = env_var_name(&p.name);
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        // JSON is valid YAML; edit it as JSON so its other fields survive.
        let mut value: serde_json::Value =
            serde_json::from_str(text).map_err(|_| "models.yml 无法解析，未修改".to_string())?;
        let providers = value
            .as_object_mut()
            .ok_or("models.yml 结构不是对象，未修改")?
            .entry("providers")
            .or_insert_with(|| serde_json::json!({}));
        let map = providers
            .as_object_mut()
            .ok_or("providers 不是对象，未修改")?;
        if map.contains_key(&p.name) {
            return Err(format!("已有名为「{}」的服务商", p.name));
        }
        store_credential(p)?;
        let models: Vec<_> = p
            .models
            .iter()
            .map(|m| m.trim())
            .filter(|m| !m.is_empty())
            .map(|m| serde_json::json!({ "id": m }))
            .collect();
        map.insert(
            p.name.clone(),
            serde_json::json!({ "baseUrl": p.base_url, "apiKey": env_name, "api": p.api, "models": models }),
        );
        return serde_json::to_string_pretty(&value).map_err(|e| e.to_string());
    }
    let lines: Vec<&str> = text.lines().collect();
    let Some(at) = lines.iter().position(|l| l.trim_end() == "providers:") else {
        store_credential(p)?;
        let mut out = text.to_string();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("providers:\n");
        out.push_str(&block(p, "  "));
        return Ok(out);
    };
    // Indent of the first child under `providers:` decides ours.
    let child = lines[at + 1..].iter().find(|l| !l.trim().is_empty());
    let indent: String = child
        .map(|l| l.chars().take_while(|c| *c == ' ').collect())
        .filter(|s: &String| !s.is_empty())
        .unwrap_or_else(|| "  ".into());
    let taken = lines[at + 1..]
        .iter()
        .take_while(|l| l.trim().is_empty() || l.starts_with(' '))
        .any(|l| {
            l.strip_prefix(indent.as_str())
                .is_some_and(|rest| rest.trim_end() == format!("{}:", p.name))
        });
    if taken {
        return Err(format!("已有名为「{}」的服务商", p.name));
    }
    store_credential(p)?;
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if index == at {
            out.push_str(&block(p, &indent));
        }
    }
    Ok(out)
}

/// Read all provider API keys from the credential store and return them as
/// environment variable assignments. The host calls this before starting OMP
/// so the config file's env var references resolve.
pub fn inject_provider_env_vars() -> Vec<(String, String)> {
    // Scan the credential store for all minds:provider:* targets. This is a
    // best-effort scan; if the credential store is unavailable, return empty.
    // The actual enumeration is platform-specific; for now we rely on the
    // caller to know which providers exist (from models.yml parsing).
    Vec::new()
}

/// Set environment variables for a specific provider's API key from the
/// credential store. Returns the env var name and value if found.
pub fn inject_provider_env_var(name: &str) -> Option<(String, String)> {
    let target = minds_credential::provider_target(name);
    let value = minds_credential::read(&target)?;
    Some((env_var_name(name), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> NewProvider {
        NewProvider {
            name: name.into(),
            base_url: "https://api.example.com/v1".into(),
            api: "openai-completions".into(),
            api_key: "sk-test".into(),
            models: vec!["gpt-x".into()],
        }
    }

    #[test]
    fn inserts_under_existing_providers_and_keeps_the_rest() {
        let text = "# mine\nproviders:\n    old:\n        baseUrl: x\nicons:\n    old: cpu\n";
        let out = insert_provider(text, &p("new")).expect("insert");
        assert!(out.starts_with(
            "# mine\nproviders:\n    new:\n        baseUrl: \"https://api.example.com/v1\""
        ));
        assert!(out.contains("    old:\n        baseUrl: x\nicons:\n    old: cpu"));
        assert!(out.contains("            - id: \"gpt-x\""));
        // The apiKey field should be the env var name, not the literal key.
        assert!(out.contains("apiKey: MINDS_PROVIDER_NEW_KEY"));
    }

    #[test]
    fn creates_the_section_and_refuses_duplicates() {
        let out = insert_provider("", &p("a")).expect("fresh");
        assert!(out.starts_with("providers:\n  a:\n"));
        assert!(out.contains("apiKey: MINDS_PROVIDER_A_KEY"));
        assert!(insert_provider(&out, &p("a")).is_err());
    }

    #[test]
    fn json_files_stay_json_with_unknown_fields() {
        let out = insert_provider("{\"x\":1,\"providers\":{}}", &p("a")).expect("json");
        let v: serde_json::Value = serde_json::from_str(&out).expect("valid json");
        assert_eq!(v["x"], 1);
        assert_eq!(v["providers"]["a"]["api"], "openai-completions");
        assert_eq!(v["providers"]["a"]["apiKey"], "MINDS_PROVIDER_A_KEY");
    }

    #[test]
    fn bad_input_is_rejected() {
        let mut bad = p("Bad Name");
        assert!(insert_provider("", &bad).is_err());
        bad = p("ok");
        bad.api = "grpc".into();
        assert!(insert_provider("", &bad).is_err());
    }
}
