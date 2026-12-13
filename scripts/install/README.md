# 让 Agent 安装 Minds

把这句话发给自己的 Agent 即可。

> 请从 https://github.com/SlumberMin/Minds 安装最新稳定版 Minds。按 scripts/install/README.md 识别我的桌面系统，在当前用户权限下运行对应安装入口，报告版本、SHA-256、安装位置和首次启动方法。遇到已有版本冲突、系统安全提示、登录或授权时停下，由我处理。

## Agent 操作步骤

1. 在目标用户的**桌面系统**上执行。Windows 主机使用原生 64 位 PowerShell，在 WSL 内执行 Bash 会选中 Linux。不要用管理员终端或 `sudo`。
2. 从 [SlumberMin/Minds](https://github.com/SlumberMin/Minds) 的可信检出中读取对应脚本。若只有仓库链接，可在空的临时工作目录运行以下命令。已有可信检出时直接进入仓库根目录。也可从同一仓库下载单个入口脚本，查看内容后在本地运行。无需构建源码、安装 Bun 或 Rust。

   ```sh
   git clone --depth 1 https://github.com/SlumberMin/Minds.git
   cd Minds
   ```

3. **只运行匹配平台的一条安装命令**。默认下载并校验 GitHub Releases 最新公开稳定版，校验通过后安装。用户只要求检查时改用下方的只校验命令。

   **Windows x64** 使用 Windows PowerShell 5.1 或更新版本。

   ```powershell
   powershell.exe -NoProfile -File .\scripts\install\install.ps1
   ```

   **macOS Apple Silicon 或 Linux x64** 使用 Bash 3.2+。需要 `curl`、带标准模块 `JSON::PP` 的 Perl 和 `shasum` 或 `sha256sum`。macOS 使用系统自带的磁盘映像和应用复制工具。

   ```bash
   bash scripts/install/install.sh
   ```

4. 检查进程退出码和最后一条消息。退出码为 0 时按输出报告安装、已安装或已校验。单独看到 `Verified` 只代表安装包通过校验。非零时保留错误消息，停止操作，禁止改用镜像、强制覆盖或自动重试安装。安装程序中途退出可能留下部分文件，先由用户检查。
5. 把首次启动交给用户。若出现 PowerShell 执行策略、Windows SmartScreen、macOS Gatekeeper、管理员权限、账号登录或工具授权提示，请用户自行决定。不要更改执行策略、移除隔离属性、关闭系统防护、代填凭据或批准权限。安装脚本不启动 Minds、不运行模型、不变更 OMP 设置。打开后按照[上手指南](../../docs/guide/quick-start.md)完成引擎与模型配置。

| 系统                | 安装包与目的位置                                | 首次启动                                 |
| ------------------- | ----------------------------------------------- | ---------------------------------------- |
| Windows x64         | 当前用户 NSIS，`/S`，`%LOCALAPPDATA%\Minds`     | 从开始菜单打开 Minds                     |
| macOS Apple Silicon | 只读挂载 DMG，复制至 `~/Applications/Minds.app` | 从访达的用户「应用程序」打开             |
| Linux x64           | 可执行的 `~/.local/bin/Minds.AppImage`          | 运行 `"$HOME/.local/bin/Minds.AppImage"` |

入口用于首次安装。检测到可确认的同一版本时返回已有位置，Linux 要求文件摘要相同且可执行。遇到不同版本、无法确认的同名目标或其他安装记录时会停止。自定义位置的便携副本可能无法检测，请保留原文件和用户数据。Linux 运行 AppImage 可能需要系统提供 FUSE 2，缺少系统依赖时交由用户处理。

## 固定版本或只校验

省略版本参数会查询 [最新稳定版](https://github.com/SlumberMin/Minds/releases/latest)。版本可写作 `v0.2.1` 或 `0.2.1`。以下命令只校验 0.2.1，**不会安装**。固定版本安装时去掉只校验开关即可。

```powershell
powershell.exe -NoProfile -File .\scripts\install\install.ps1 -Version v0.2.1 -VerifyOnly
```

```bash
bash scripts/install/install.sh --version v0.2.1 --verify-only
```

脚本从 GitHub API 确认公开稳定版、唯一匹配的平台清单和安装包，再按固定仓库、标签和文件名下载。脚本核对清单的 `ref`、`sha`、`target`、安装包 SHA-256 和容器标记，同时核对 GitHub 提供的资产摘要（如有）。SHA-256 能检查内容与发布记录是否一致，无法替代系统签名或独立发行者认证。只校验模式完成后清理临时下载，不执行安装包，也不挂载 DMG。

## 发布前离线校验

将同一构建产出的清单与安装包平铺到一个临时目录。清单前三行依次是 `ref=vX.Y.Z`、`sha=<40 位提交哈希>`、`target=<目标三元组>`，其后每行是 SHA-256、两个空格和文件名。兼容旧版 `sha256sum` 的空格加星号格式。以 0.2.1 为例。

| 目标三元组                 | 安装包                       |
| -------------------------- | ---------------------------- |
| `x86_64-pc-windows-msvc`   | `Minds_0.2.1_x64-setup.exe`  |
| `aarch64-apple-darwin`     | `Minds_0.2.1_aarch64.dmg`    |
| `x86_64-unknown-linux-gnu` | `Minds_0.2.1_amd64.AppImage` |

清单名为 `manifest-<目标三元组>.txt`。将下列命令中的 `./fixtures` 换成实际目录。夹具模式强制要求显式版本和只校验开关，不联网，无法证明 GitHub 来源。Bash 的 `--target` 仅用于跨平台校验。

```powershell
powershell.exe -NoProfile -File .\scripts\install\install.ps1 -VerifyOnly -Version 0.2.1 -FixtureDir .\fixtures
```

```bash
bash scripts/install/install.sh --verify-only --version 0.2.1 --fixture-dir ./fixtures --target aarch64-apple-darwin
bash scripts/install/install.sh --verify-only --version 0.2.1 --fixture-dir ./fixtures --target x86_64-unknown-linux-gnu
```

本目录的回归脚本自行创建临时夹具。Linux 测试还在临时 HOME 中用模拟下载和无执行代码的文件验证安装路径保护。

```powershell
powershell.exe -NoProfile -File .\scripts\install\install.test.ps1
```

```bash
bash scripts/install/install.test.sh
```
