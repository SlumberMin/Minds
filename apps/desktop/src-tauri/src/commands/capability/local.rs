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
    // Live test: `help()` prints by itself; a top-level `return` is a
    // SyntaxError in the vm script ego-browser runs.
    let live = output_with_timeout(
        std::process::Command::new(&path).args(["nodejs", "help()"]),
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
                let detail = String::from_utf8_lossy(&o.stderr);
                let first = detail.lines().next().unwrap_or("").trim();
                if first.is_empty() {
                    Err("ego-browser 无法执行测试脚本".into())
                } else {
                    Err(format!("ego-browser 无法执行测试脚本：{first}"))
                }
            }
        }),
    )
}

const EGO_ZIP_URL: &str =
    "https://github.com/citrolabs/ego-lite/releases/download/v2.3.0/ego-browser-v2.3.0.zip";
/// Digest of the pinned release asset above (GitHub release metadata).
const EGO_ZIP_SHA256: &str = "0f4ad8bade2472d3141d9e580ebfeda617644628ca7a4bc516351f2b27f7747a";
const EGO_INSTALL_ENTRY: &str = "agent-skills/ego-browser/scripts/install.ps1";

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn ego_install_script(zip_bytes: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|e| format!("安装包无法读取：{e}"))?;
    let mut entry = archive
        .by_name(EGO_INSTALL_ENTRY)
        .map_err(|_| "安装包缺少官方安装脚本".to_string())?;
    let mut script = Vec::new();
    entry
        .read_to_end(&mut script)
        .map_err(|e| format!("安装脚本读取失败：{e}"))?;
    Ok(script)
}

/// Download the pinned ego bundle, verify its digest, and run the official
/// install script. The script checks the installer signature itself, may
/// raise a UAC prompt only the user can answer, and starts onboarding;
/// an already-installed machine is a no-op.
pub(super) fn install_ego_lite() -> Result<(), String> {
    if which_ego_browser().is_some() {
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| format!("下载安装包失败：{e}"))?;
    let bytes = client
        .get(EGO_ZIP_URL)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|e| format!("下载安装包失败：{e}"))?
        .bytes()
        .map_err(|e| format!("读取安装包失败：{e}"))?;
    if sha256_hex(&bytes) != EGO_ZIP_SHA256 {
        return Err("安装包校验失败（来源或版本不一致），已停止安装".into());
    }
    let script = ego_install_script(&bytes)?;
    let dir = std::env::temp_dir().join("minds-ego-install");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建安装目录失败：{e}"))?;
    let path = dir.join("install.ps1");
    std::fs::write(&path, script).map_err(|e| format!("写入安装脚本失败：{e}"))?;
    let output = output_with_timeout(
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&path),
        std::time::Duration::from_secs(900),
    )?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("退出码非零");
    Err(format!("官方安装脚本失败：{detail}"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn sha256_hex_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn ego_install_script_extracts_only_the_official_entry() {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer
            .start_file(EGO_INSTALL_ENTRY, options)
            .expect("entry");
        writer.write_all(b"install-body").expect("body");
        writer.start_file("other.txt", options).expect("other");
        writer.write_all(b"decoy").expect("decoy body");
        let bytes = writer.finish().expect("finish").into_inner();
        assert_eq!(
            ego_install_script(&bytes).expect("extract"),
            b"install-body"
        );

        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer.start_file("other.txt", options).expect("entry");
        writer.write_all(b"x").expect("body");
        let bytes = writer.finish().expect("finish").into_inner();
        assert!(ego_install_script(&bytes).is_err());
    }
}
