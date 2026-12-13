use super::record;
use minds_capability::Check;

const CONTEXT_MODE_NPM: &str = "context-mode";

fn output_with_timeout(
    command: &mut std::process::Command,
    timeout: std::time::Duration,
) -> Result<std::process::Output, String> {
    minds_runtime::console::output_bounded(minds_runtime::console::hide_window(command), timeout)
        .map_err(|e| e.to_string())
}

/// Check if ego-lite is installed by looking for the ego-browser CLI.
pub(super) fn verify_ego_lite(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "ego-lite";
    // Check if ego-browser command is available.
    let installed = which_ego_browser();
    record(
        reg,
        id,
        Check::Installed,
        if installed.is_some() {
            Ok(())
        } else {
            Err("ego-browser 命令未找到，请先安装 ego(lite) 浏览器".into())
        },
    )?;
    let path = installed.ok_or_else(|| "ego-browser 未安装".to_string())?;
    // Check if it responds to --version.
    let runtime = output_with_timeout(
        std::process::Command::new(&path).arg("--version"),
        std::time::Duration::from_secs(30),
    )
    .map_err(|e| format!("运行 ego-browser --version 失败：{e}"));
    record(
        reg,
        id,
        Check::RuntimeLoadable,
        runtime.and_then(|o| {
            o.status
                .success()
                .then_some(())
                .ok_or_else(|| "ego-browser --version 失败".into())
        }),
    )?;
    // Check if it has the expected tools by running `ego-browser skill`.
    let tools = output_with_timeout(
        std::process::Command::new(&path).arg("skill"),
        std::time::Duration::from_secs(60),
    )
    .map_err(|e| format!("运行 ego-browser skill 失败：{e}"));
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("ego-browser skill 命令失败".into())
            }
        }),
    )?;
    // Live test: try a simple snapshot command.
    let live = output_with_timeout(
        std::process::Command::new(&path).args(["nodejs", "return help()"]),
        std::time::Duration::from_secs(60),
    )
    .map_err(|e| format!("运行 ego-browser 测试失败：{e}"));
    record(
        reg,
        id,
        Check::LiveTest,
        live.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("ego-browser 无法执行测试脚本".into())
            }
        }),
    )
}

/// Find the ego-browser executable in PATH or common locations.
fn which_ego_browser() -> Option<String> {
    // Try PATH first.
    if let Ok(output) = output_with_timeout(
        std::process::Command::new("where").arg("ego-browser"),
        std::time::Duration::from_secs(5),
    ) && output.status.success()
    {
        let path = String::from_utf8_lossy(&output.stdout);
        if let Some(first) = path.lines().next() {
            return Some(first.to_string());
        }
    }
    // Check common Windows install locations.
    let home = std::env::var("USERPROFILE").ok()?;
    let candidates = [
        format!("{home}\\.local\\share\\ego\\ego-browser.exe"),
        format!("{home}\\AppData\\Local\\ego\\ego-browser.exe"),
        format!("{home}\\AppData\\Roaming\\ego\\ego-browser.exe"),
    ];
    candidates
        .into_iter()
        .find(|path| std::path::Path::new(path).exists())
}

/// Check if context-mode is installed by looking for the CLI.
pub(super) fn verify_context_mode(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "context-mode";
    // Check if context-mode command is available via npx.
    let installed = output_with_timeout(
        std::process::Command::new("npx").args(["--no-install", CONTEXT_MODE_NPM, "--version"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 npx {CONTEXT_MODE_NPM} 失败：{e}"));
    record(
        reg,
        id,
        Check::Installed,
        match installed {
            Ok(output) if output.status.success() => Ok(()),
            Ok(_) => Err(format!(
                "{CONTEXT_MODE_NPM} 未安装，请运行 npm install -g {CONTEXT_MODE_NPM}"
            )),
            Err(e) => Err(e),
        },
    )?;
    // Check if it responds to --help.
    let runtime = output_with_timeout(
        std::process::Command::new("npx").args(["--no-install", CONTEXT_MODE_NPM, "--help"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 {CONTEXT_MODE_NPM} --help 失败：{e}"));
    record(
        reg,
        id,
        Check::RuntimeLoadable,
        runtime.and_then(|o| {
            o.status
                .success()
                .then_some(())
                .ok_or_else(|| "context-mode --help 失败".into())
        }),
    )?;
    // Check if MCP tools are listed.
    let tools = output_with_timeout(
        std::process::Command::new("npx").args(["--no-install", CONTEXT_MODE_NPM, "tools"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 {CONTEXT_MODE_NPM} tools 失败：{e}"));
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("context-mode tools 命令失败".into())
            }
        }),
    )?;
    // Live test: run doctor command.
    let live = output_with_timeout(
        std::process::Command::new("npx").args(["--no-install", CONTEXT_MODE_NPM, "doctor"]),
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| format!("运行 {CONTEXT_MODE_NPM} doctor 失败：{e}"));
    record(
        reg,
        id,
        Check::LiveTest,
        live.and_then(|o| {
            if o.status.success() {
                Ok(())
            } else {
                Err("context-mode doctor 检查失败".into())
            }
        }),
    )
}

/// Check if Hindsight REST API is reachable.
pub(super) async fn verify_hindsight(reg: &mut minds_capability::Registry) -> Result<(), String> {
    let id = "hindsight";
    let base = "http://localhost:8888";
    // Check if the server is reachable.
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;
    let installed = http
        .get(format!("{base}/health"))
        .send()
        .await
        .map_err(|e| format!("连接 Hindsight 失败：{e}"));
    record(
        reg,
        id,
        Check::Installed,
        match installed {
            Ok(response) if response.status().is_success() => Ok(()),
            Ok(_) => Err("Hindsight 服务未运行，请先启动（Docker 或 pip）".to_string()),
            Err(e) => Err(e),
        },
    )?;
    // Check if API responds.
    let runtime = http
        .get(format!("{base}/api/v1/banks"))
        .send()
        .await
        .map_err(|e| format!("请求 banks 失败：{e}"));
    record(
        reg,
        id,
        Check::RuntimeLoadable,
        runtime.and_then(|r| {
            r.status()
                .is_success()
                .then_some(())
                .ok_or_else(|| "Hindsight banks 请求失败".into())
        }),
    )?;
    // Check if retain tool is available via MCP.
    let tools = http
        .get(format!("{base}/mcp/default/tools"))
        .send()
        .await
        .map_err(|e| format!("请求 MCP tools 失败：{e}"));
    record(
        reg,
        id,
        Check::ToolsAvailable,
        tools.and_then(|r| {
            if r.status().is_success() {
                Ok(())
            } else {
                Err("MCP 端点不可用".into())
            }
        }),
    )?;
    // The verification probe must never insert a test memory (ADR-0030).
    let live = http
        .get(format!("{base}/api/v1/banks/default"))
        .send()
        .await
        .map_err(|e| format!("读取默认记忆库失败：{e}"));
    record(
        reg,
        id,
        Check::LiveTest,
        live.and_then(|r| {
            if r.status().is_success() {
                Ok(())
            } else {
                Err("读取默认记忆库失败".into())
            }
        }),
    )
}
