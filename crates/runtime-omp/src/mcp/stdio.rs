use super::*;

/// Host-only launch data. Never serialize arguments or the environment to the UI.
#[derive(PartialEq, serde::Deserialize)]
pub struct StdioServer {
    #[serde(skip)]
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    pub cwd: Option<PathBuf>,
    #[serde(rename = "timeout")]
    pub timeout_ms: Option<f64>,
}

/// Share the settings parser and enablement rules. A malformed list or flag
/// must never silently enable a child process.
pub fn stdio_servers_at(path: &Path) -> Result<Vec<StdioServer>, McpError> {
    let (document, _) = read_document(path)?;
    for key in ["enabledServers", "disabledServers"] {
        if let Some(list) = document.get(key)
            && !list
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string))
        {
            return Err(McpError::Malformed(format!("{key} 必须是字符串数组")));
        }
    }
    let Some(servers) = document.get("mcpServers") else {
        return Ok(Vec::new());
    };
    let map = servers
        .as_object()
        .ok_or_else(|| McpError::Malformed("mcpServers 不是对象".into()))?;
    let mut launches = Vec::new();
    for (name, entry) in map {
        let invalid = || McpError::InvalidServer(format!("{name} 的 stdio 启动配置无效"));
        if !entry.is_object()
            || entry.get("enabled").is_some_and(|v| !v.is_boolean())
            || entry.get("type").is_some_and(|v| !v.is_string())
        {
            return Err(invalid());
        }
        let server = describe(name, entry, &document);
        if !server.enabled || matches!(server.transport.as_str(), "http" | "sse") {
            continue;
        }
        if !valid_name(name) || server.transport != "stdio" || server.target.trim().is_empty() {
            return Err(invalid());
        }
        let mut launch: StdioServer =
            serde_json::from_value(entry.clone()).map_err(|_| invalid())?;
        if launch.command.contains('\0')
            || launch.args.iter().any(|arg| arg.contains('\0'))
            || launch
                .env
                .iter()
                .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
            || launch
                .timeout_ms
                .is_some_and(|ms| !(0.0..=u32::MAX as f64).contains(&ms))
        {
            return Err(invalid());
        }
        launch.name = server.name;
        launches.push(launch);
    }
    Ok(launches)
}
