<div align="center">

<img src="apps/desktop/src-tauri/icons/icon.png" width="96" alt="Minds" />

# Minds

**One Workspace. Many Minds.**

让 AI 在你的项目里写代码——每一步都看得见、管得住、退得回。

[![Release](https://img.shields.io/github/v/release/SlumberMin/Minds?label=%E4%B8%8B%E8%BD%BD&color=0b6be3)](https://github.com/SlumberMin/Minds/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/SlumberMin/Minds/ci.yml?branch=main&label=CI)](https://github.com/SlumberMin/Minds/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-lightgrey)](LICENSE)
![Platforms](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-supported-lightgrey)
![Telemetry](https://img.shields.io/badge/telemetry-none-2ea043)

[下载](#下载) · [快速上手](docs/guide/quick-start.md) · [功能](#为什么是-minds) · [隐私](#隐私与数据边界) · [参与开发](#参与开发)

</div>

---

## 为什么是 Minds

大多数 AI 编程工具要么是聊天框，要么是黑盒。Minds 是一张**桌面指挥台**：AI 负责干活，你负责做决定。

|                        |                                                                                          |
| ---------------------- | ---------------------------------------------------------------------------------------- |
| **它在你的项目里工作** | 打开一个文件夹，任务就在那里运行。对话、文件树、编辑器、Diff、终端、Git 在同一个窗口。   |
| **危险操作先问你**     | 写文件、执行命令前弹出审批。规则和钩子由宿主复核，界面伪造不了「同意」。                 |
| **改了什么一目了然**   | 每回合结束出现改动卡：改了哪些文件、目标是什么、有没有越出项目目录，一键看 Diff。        |
| **改坏了能退回**       | 批准写入、放弃改动前都会自动快照，任何一个文件都能从历史恢复。                           |
| **验证看真实结果**     | 一键运行项目自带的 test / lint，外加内置的冲突标记与调试残留审查。改动后旧结果自动过期。 |
| **快**                 | 会话切换 9 ms，首屏 0.07 s（真机实测）；编辑器按需加载。                                 |
| **好看，而且克制**     | 系统强调色、胶囊控件、带弹性的微交互；Windows 上命令面板是真正折射壁纸的原生液态玻璃。   |

## 下载

| 平台                | 安装包                                                                                                                               |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Windows 10 / 11     | [`.msi`](https://github.com/SlumberMin/Minds/releases/latest) 或 [`-setup.exe`](https://github.com/SlumberMin/Minds/releases/latest) |
| macOS（Apple 芯片） | [`.dmg`](https://github.com/SlumberMin/Minds/releases/latest)                                                                        |
| Linux               | [`.deb`](https://github.com/SlumberMin/Minds/releases/latest) 或 [`.AppImage`](https://github.com/SlumberMin/Minds/releases/latest)  |

> 安装包暂未签名。Windows 提示「已保护你的电脑」时点 **更多信息 → 仍要运行**；macOS 在 **系统设置 → 隐私与安全性** 里允许。每个平台附 `manifest-*.txt`，含提交 SHA 与安装包 SHA-256，可自行核对。

## 三分钟上手

1. **打开 Minds**：四页新手教程带你认识一遍，可跳过。
2. **准备引擎**：没装 [Oh My Pi](https://github.com/can1357/oh-my-pi) 引擎？点「自动下载」，按 SHA-256 校验，不覆盖你自己装的版本。
3. **连接模型**：在终端运行 `omp setup` 登录或填 API key——Minds 不保存你的密钥。
4. **开始任务**：打开项目，写下你想完成的事，按 Enter。

```text
打开项目 → 描述目标 → 审批写入（自动快照）→ 改动卡：查看 Diff · 运行检查 · 历史与恢复
```

| 快捷键                 | 作用                   |
| ---------------------- | ---------------------- |
| `Ctrl` `K`             | 命令面板               |
| `Ctrl` `N`             | 新建任务               |
| `Ctrl` `1` / `2` / `3` | 工作台 / 工作区 / 设置 |
| `Shift` `F10`          | 当前对象的右键菜单     |

完整说明与排错见 [快速上手](docs/guide/quick-start.md)。

## 隐私与数据边界

Minds **不做遥测、不联网上报**。这是可以核对的事实，不是承诺。

- **读取**：`~/.omp/agent/sessions/`（会话列表）、你打开的文件夹、`omp config` 的输出。
- **写入**：只写你保存的文件、Minds 自己的设置与本地日志、文件快照。OMP 的配置一律通过 `omp config set` 修改，从不直接编辑 `config.yml` / `models.yml`。
- **网络**：只有你自己的模型请求，由 OMP 直接发往你配置的服务商，Minds 不代理、不中转。
- **日志脱敏**：写入前按形状替换疑似凭证（`sk-…`、`ghp_…`、`authorization:`、`api_key=`）。

## 设计原则

| 原则           | 含义                                                         |
| -------------- | ------------------------------------------------------------ |
| OMP 是核心     | 不重写 Runtime，只走官方 RPC / CLI，不解析终端输出           |
| 宿主说了算     | 审批、路径规则、钩子、快照都在 Rust 宿主执行，界面只显示结论 |
| 真实能力才上屏 | 没有数据支撑的进度、风险等级、「已验证」一律不画             |
| 不破坏你的环境 | 合并写入、保留未知字段，不替你放行工具，也不悄悄收紧权限     |

## 工具系统 (MTS)

Minds 内置统一的工具系统（Minds Tool System），让 AI 和用户可以调用结构化工具完成复杂任务。

| 能力              | 说明                                                  |
| ----------------- | ----------------------------------------------------- |
| **26+ 内置工具**  | 桌面自动化、Git 操作、文件管理、系统信息等，开箱即用  |
| **MCP 集成**      | 自动发现并加载 MCP 服务器工具，与 Claude/GPT 生态互通 |
| **配方 (Recipe)** | YAML 定义多步工作流，步骤间变量传递，复杂任务一键执行 |
| **管道编辑器**    | 可视化拖拽编排工具链，节点连线构建自动化流程          |
| **权限控制**      | 每个工具可设 allow/ask/deny，破坏性操作强制确认       |
| **审计追踪**      | 所有执行记录写入 SQLite，含参数哈希、耗时、状态       |
| **安全审计**      | 自动扫描权限风险、依赖漏洞，给出修复建议              |
| **健康监控**      | 实时检查工具可用性，统计成功率和响应时间              |
| **沙箱执行**      | 可选隔离执行环境，限制超时、内存、网络访问            |
| **版本管理**      | 工具多版本并存，支持切换和回滚                        |
| **导出分享**      | 工具配置导出为 JSON/YAML，团队内共享                  |

工具界面提供 12 个视图：工具列表、配方、管道、工具包、市场、产物、分析、性能、依赖图、健康、安全、文档。

## 技术栈

Tauri 2 · Rust · TypeScript · React · Vite · Bun · Tailwind CSS · Zustand · Monaco · xterm.js · D3D11 原生玻璃（[liquid-glass](https://github.com/alphamerics/liquid-glass)）

```
apps/desktop/     Tauri 2 桌面应用（src/ 渲染层，src-tauri/ 系统宿主）
crates/           不依赖 tauri 的 Rust 领域 crate（runtime、git、workspace、glass…）
packages/         可复用 TypeScript 包（runtime-contract、ui）
docs/             研究 · 架构 · 设计 · 过程记录与 ADR
```

## 参与开发

前置：Bun ≥ 1.4.4、Rust stable、Tauri 2 的[平台依赖](https://v2.tauri.app/start/prerequisites/)。

```sh
bun install          # 安装依赖
bun run dev          # 桌面开发模式（Vite + Tauri）
bun run dev:web      # 浏览器预览：内置合成 Runtime，无需 OMP、凭证或模型
bun run check:all    # 全部门禁：类型、lint、测试、设计、架构、Rust
bun run package:win  # 本机打 Windows 安装包（含玻璃 broker）
```

浏览器预览支持 `?script=interactions`（全部交互卡片）和 `?runtime=missing`（演示安装引导）。

从 [`docs/`](docs/README.md) 开始读；架构见 [架构总览](docs/architecture/README.md)，决策见 [ADR](docs/process/adr/README.md)，规范见 [CONTRIBUTING](CONTRIBUTING.md)。欢迎 Issue 与 PR。

## 致谢

[Oh My Pi](https://github.com/can1357/oh-my-pi) 提供 Runtime；[liquid-glass](https://github.com/alphamerics/liquid-glass) 提供原生玻璃；[ui-moments](https://github.com/guanmo-ai/ui-moments) 启发了控件动效。完整清单见 [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.md)。

## 许可证

[MIT](LICENSE) © 2026 RiverSlumber
