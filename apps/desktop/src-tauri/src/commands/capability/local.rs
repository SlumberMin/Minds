use super::record;
use minds_capability::Check;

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
                let first: String = detail
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("")
                    .chars()
                    .take(240)
                    .collect();
                if first.is_empty() {
                    Err(format!("ego-browser 测试失败，{}", o.status))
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
    if !cfg!(windows) {
        return Err(
            "仅 Windows 支持自动安装。请安装官方 ego-browser 并将其加入 PATH，再检测。".into(),
        );
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| format!("下载安装包失败：{e}"))?;
    let response = client
        .get(EGO_ZIP_URL)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|e| format!("下载安装包失败：{e}"))?;
    let mut bytes = Vec::new();
    use std::io::Read as _;
    response
        .take(4 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取安装包失败：{e}"))?;
    if sha256_hex(&bytes) != EGO_ZIP_SHA256 {
        return Err("安装包校验失败（来源或版本不一致），已停止安装".into());
    }
    let script = ego_install_script(&bytes)?;
    let dir = std::env::temp_dir().join(format!("minds-ego-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).map_err(|e| format!("创建安装目录失败：{e}"))?;
    let path = dir.join("install.ps1");
    let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let result = std::fs::write(&path, script)
        .map_err(|e| format!("写入安装脚本失败：{e}"))
        .and_then(|()| {
            output_with_timeout(
                std::process::Command::new(shell)
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&path),
                std::time::Duration::from_secs(900),
            )
        });
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir(dir);
    let output = result.map_err(|e| format!("运行安装脚本失败：{e}"))?;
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
fn which_ego_browser() -> Option<std::path::PathBuf> {
    let name = if cfg!(windows) {
        "ego-browser.exe"
    } else {
        "ego-browser"
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Some(found) = std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
    {
        return Some(found);
    }
    let home = std::path::PathBuf::from(
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?,
    );
    if !home.is_absolute() {
        return None;
    }
    [
        ".local/share/ego/active_version_dir",
        ".local/share/ego",
        "AppData/Local/ego",
        "AppData/Roaming/ego",
    ]
    .into_iter()
    .map(|dir| home.join(dir).join(name))
    .find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    #[ignore = "requires an installed ego-browser CLI"]
    fn installed_ego_browser_passes_every_check() {
        let mut reg = minds_capability::Registry::default();
        reg.install(super::super::manifest("ego-lite").unwrap())
            .unwrap();
        verify_ego_lite(&mut reg).unwrap();
        assert_eq!(
            reg.get("ego-lite").unwrap().status,
            minds_capability::Status::Ready
        );
    }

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
