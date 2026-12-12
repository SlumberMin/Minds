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

[下载](#下载) · [快速上手](docs/guide/quick-start.md) · [功能](#功能清单) · [架构](#架构) · [对比](#与同类产品对比) · [隐私](#隐私与数据边界) · [参与开发](#参与开发)

</div>

---

## 为什么是 Minds

大多数 AI 编程工具要么是聊天框，要么是黑盒。Minds 是一张**桌面指挥台**：AI 负责干活，你负责做决定。底层 Runtime 使用 [Oh My Pi](https://github.com/can1357/oh-my-pi)（OMP），但界面、审批、追踪与工具系统全部是 Minds 自己的——换 Runtime 时这一层不重写，因为它只依赖 Minds 的领域模型。

|                        |                                                                                                       |
| ---------------------- | ----------------------------------------------------------------------------------------------------- |
| **它在你的项目里工作** | 打开一个文件夹，任务就在那里运行。对话、文件树、编辑器、Diff、终端、Git 在同一个窗口。                |
| **危险操作先问你**     | 写文件、执行命令前弹出审批。规则、路径判断和钩子由宿主复核，界面伪造不了「同意」。                    |
| **改了什么一目了然**   | 每回合结束出现改动卡：改了哪些文件、目标是什么、有没有越出项目目录，一键看 Diff。                     |
| **改坏了能退回**       | 批准写入、放弃改动前都会自动快照，任何一个文件都能从历史恢复。                                        |
| **验证看真实结果**     | 一键运行项目自带的 test / lint，外加内置的冲突标记与调试残留审查。改动后旧结果自动过期。              |
| **每一步都可观测**     | 每次执行的调用链、耗时、错误分类（A 参数无效 … J 未知）和用量进入追踪库；可靠性面板按工具与分类汇总。 |
| **快**                 | 会话切换 9 ms、首屏约 0.07 s（2026-12 真机实测记录）；编辑器按需加载。                                |
| **好看，而且克制**     | 系统强调色、胶囊控件、带弹性的微交互；Windows 上命令面板是真正折射壁纸的原生液态玻璃。                |

## 功能清单

状态标注以代码为准：**完整** = 有入口、有实现、有测试；**部分** = 主体可用但有已知边界；**实验** = 默认关闭或需显式开启。

| 功能                                                                 | 状态 | 说明                                                                                   |
| -------------------------------------------------------------------- | ---- | -------------------------------------------------------------------------------------- |
| 多会话工作台（流式对话、分支树、图片附件、斜杠命令）                 | 完整 | 事件全部走结构化 RPC 帧，不解析终端输出                                                |
| 模型切换与思考等级                                                   | 完整 | 等级走 OMP 原生接口，会话级持久化，Minds 不写用户配置                                  |
| 宿主审批（路径规则、钩子复核、会话级放行）                           | 完整 | 规则不满足时界面点「允许」也放行不了                                                   |
| 快照与历史恢复                                                       | 完整 | 写入前自动快照，含工作区归属校验                                                       |
| 检查运行（test/lint 预设 + 审查）                                    | 完整 | 结果随改动过期；冲突标记与调试残留审查内置                                             |
| 记忆（项目/全局，写入需确认）                                        | 完整 | 「记住：…」规则提取 + 审批卡落盘；模型提取未做                                         |
| 能力中心（AnySearch / Context7 / context-mode / Hindsight / OpenUI） | 部分 | 安装/验证/启停齐全的按能力逐个标注于界面；OpenUI 为可选安装                            |
| 工具系统（网关：校验→权限→审计→执行）                                | 完整 | 配方经网关执行；重试仅对声明幂等的瞬态错误；静态健康/安全评估在界面明示为静态评估      |
| MCP 集成                                                             | 部分 | stdio 服务器经网关接入；环境在启动时按秘密形状过滤                                     |
| 任务策略层（分类、契约、证据门禁）                                   | 完整 | 规则分类不调用 LLM；完成声明必须由证据支撑                                             |
| 上下文编译（分层预算、来源标签）                                     | 完整 | 预算按模块分配、永不超支（离线基准断言）；历史压缩归 OMP                               |
| 执行追踪与可靠性面板                                                 | 完整 | span 树、错误分类、按工具聚合、token 与缓存计数                                        |
| 智能基础设施评测                                                     | 部分 | 指标与 A/B 对比层完整；运行器接真实模型为 `--live` 显式模式                            |
| 桌面自动化工具（截图/输入/UI 操作）                                  | 完整 | 截屏强制询问；操作类工具按破坏性标注                                                   |
| 液态玻璃与外观                                                       | 完整 | 系统材质 + 设计 token 门禁；不支持的平台自动退实色                                     |
| 用户共创 Skill（`minds-contribute`）                                 | 完整 | 让你的 Agent 按仓库规范改代码并走 PR 流程，见 [技能](skills/minds-contribute/SKILL.md) |

## 架构

```text
┌──────────────────────────── 渲染层（React + TypeScript）────────────────────────────┐
│  features/*（对话、工作区、工具、追踪、设置…）  │  packages/ui 设计系统             │
│  packages/runtime-contract：领域事件模型与边界校验（唯一事件形状）                    │
└───────────────────────────────┬───────────────────────────────────────────────────┘
                                │  Tauri IPC（只有 bridge/ 可 import @tauri-apps/api）
┌───────────────────────────────▼───────────── Rust 宿主 ─────────────────────────────┐
│  commands/* 薄适配 → crates/* 领域逻辑（不依赖 tauri）                               │
│  审批复核 · 上下文编译 · 脱敏 · 快照 · 追踪落库（本地 SQLite）                        │
└───────────────────────────────┬───────────────────────────────────────────────────┘
                                │  omp --mode rpc-ui（结构化帧）/ omp CLI 子命令
                        Oh My Pi Runtime（官方接口，不修改、不 fork）
```

- **领域隔离**：OMP 的 wire 类型只存在于 `crates/runtime-omp` 与 `crates/vendor/`，UI 与共享包对 OMP 零感知。
- **宿主权威**：审批、路径规则、钩子、快照校验都在 Rust 宿主执行；渲染层只能提交答案，不能自证。
- **可观测**：事件流旁路进追踪库（脱敏后落盘），错误带 A–J 分类与恢复动作，可靠性面板按根因聚合。

## 与同类产品对比

按产品类别陈述倾向，不点名断言各竞品现状（细节核验见 [docs/research/04](docs/research/04-comparison-and-reuse.md)）。

| 维度         | 聊天框类     | IDE 内嵌类   | 终端类       | Minds                                              |
| ------------ | ------------ | ------------ | ------------ | -------------------------------------------------- |
| 审批可信度   | 界面拦截为主 | 编辑器内确认 | 配置文件规则 | 宿主复核，界面伪造不了结果                         |
| 改坏后的恢复 | 靠 Git       | 靠编辑器撤销 | 靠 Git       | 每次写入前自动快照，可逐文件恢复                   |
| 执行可观测   | 会话记录     | 终端日志     | 终端日志     | span 树 + 错误分类 + 按工具可靠性聚合              |
| 完成真实性   | 自我声明     | 自我声明     | 自我声明     | 声明需证据（退出码/测试/diff），无证据不算完成     |
| 工具失败处理 | 报错即停     | 报错即停     | 报错即停     | 分类后仅对幂等工具的瞬态错误自动重试，有上限与指纹 |
| 数据边界     | 云端账号     | 本地工程     | 本地工程     | 无遥测；密钥只从系统凭证存储注入，不落盘明文       |
| 跨平台       | Web 为主     | 随 IDE       | 随终端       | Win/macOS/Linux 安装包由同一 CI 矩阵构建           |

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

| 快捷键        | 作用               |
| ------------- | ------------------ |
| `Ctrl` `K`    | 命令面板           |
| `Ctrl` `N`    | 新建任务           |
| `Ctrl` `1`    | 工作台             |
| `Ctrl` `2`    | 工作区文件         |
| `Ctrl` `3`    | 追踪               |
| `Ctrl` `4`    | 工具               |
| `Ctrl` `,`    | 设置               |
| `Shift` `F10` | 当前对象的右键菜单 |

完整说明与排错见 [快速上手](docs/guide/quick-start.md)。

## 隐私与数据边界

Minds **不做遥测、不联网上报**。这是可以核对的事实，不是承诺。

- **读取**：`~/.omp/agent/sessions/`（会话列表）、你打开的文件夹、`omp config` 的输出。
- **写入**：只写你保存的文件、Minds 自己的设置与本地日志、文件快照。OMP 的配置一律通过 `omp config set` 修改，从不直接编辑 `config.yml` / `models.yml` 的语义。
- **网络**：只有你自己的模型请求，由 OMP 直接发往你配置的服务商，Minds 不代理、不中转。MCP 服务器与脚本子进程的启动环境按秘密形状过滤。
- **日志脱敏**：写入前按形状替换疑似凭证（`sk-…`、`ghp_…`、`authorization:`、`api_key=` 等），追踪载荷同理。

## 设计原则

| 原则           | 含义                                                          |
| -------------- | ------------------------------------------------------------- |
| OMP 是核心     | 不重写 Runtime，只走官方 RPC / CLI，不解析终端输出            |
| 宿主说了算     | 审批、路径规则、钩子、快照都在 Rust 宿主执行，界面只显示结论  |
| 真实能力才上屏 | 没有数据支撑的进度、风险等级、「已验证」一律不画              |
| 不破坏你的环境 | 合并写入、保留未知字段，不替你放行工具，也不悄悄收紧权限      |
| 先证据后结论   | 完成声明必须有退出码/测试/diff 等证据；失败证据优先于成功证据 |

## 工具系统 (MTS)

Minds 内置统一的工具系统（Minds Tool System）：所有调用（Agent 的或你在界面点按的）都经同一网关——schema 校验 → 权限判定（含审批卡）→ 审计 → 执行。

| 能力              | 说明                                                                       |
| ----------------- | -------------------------------------------------------------------------- |
| **内置工具**      | 开发、桌面自动化、Git、文件等工具随应用装配，开箱即用                      |
| **网关与权限**    | 每个工具可设 allow/ask/deny；截图、破坏性操作强制确认                      |
| **失败恢复**      | 错误先分类（A–J）；仅声明幂等的瞬态错误自动重试（上限 3 次、错误指纹聚合） |
| **MCP 集成**      | stdio MCP 服务器自动发现工具并注册，环境按秘密形状过滤                     |
| **配方 (Recipe)** | YAML 多步工作流经网关执行，错误不记成功，步骤可续行                        |
| **管道编辑器**    | 可视化编排工具链（规划层）；执行走配方通道                                 |
| **审计追踪**      | 执行记录写 SQLite：参数哈希、耗时、状态、错误码                            |
| **静态评估**      | 健康与安全审计基于工具注解的静态评估，界面明示「不代表运行时防护」         |
| **清单限额**      | 沙箱为清单限额（超时/输出/注解兼容性），不承诺 OS 级隔离                   |
| **导出分享**      | 工具导出为可移植包；导入只注册工具，不自动应用包内权限规则                 |

工具界面提供工具列表、配方、管道、工具包、市场、产物、执行历史、性能与依赖图等视图（以界面实际为准）。

## 工程质量

- 全门禁 `bun run check:all`：类型、Biome lint、前端测试（~430 例）、设计 lint（裸色值/字号/对比度）、token 漂移、clip 审计（阴影/裁切/字号）、架构门禁（分层、400 行、引擎词汇隔离）、Rust fmt/clippy/测试（~670 例）与运行时锁校验。
- 三平台 CI 按同一矩阵构建与测试（见 `.github/workflows/`）。
- 设计验收三条硬标准：五种状态全覆盖、零 AI 味、无裸值（[docs/design](docs/design/README.md)）。
- 2026-12 完成过一次全仓审计（40+ 项确定性缺陷已修复并逐项复核）：[32 号审计报告](docs/research/32-comprehensive-audit.md)。

## 技术栈

Tauri 2 · Rust · TypeScript · React · Vite · Bun · Tailwind CSS · Zustand · Monaco · xterm.js · D3D11 原生玻璃（[liquid-glass](https://github.com/alphamerics/liquid-glass)）

```text
apps/desktop/     Tauri 2 桌面应用（src/ 渲染层，src-tauri/ 系统宿主）
crates/           不依赖 tauri 的 Rust 领域 crate（runtime、runtime-omp、tool-system、agent-trace、context-compiler…）
packages/         可复用 TypeScript 包（runtime-contract、ui、expression）
eval/             评测任务集、指标统计与 A/B 对比（--live 实运行 / 离线结构判定）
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
cargo run -p minds-eval-runner -- --live --tasks implement-sum   # 单个评测任务实运行
```

浏览器预览支持 `?script=interactions`（全部交互卡片）和 `?runtime=missing`（演示安装引导）。

从 [`docs/`](docs/README.md) 开始读；架构见 [架构总览](docs/architecture/README.md)，决策见 [ADR](docs/process/adr/README.md)，规范见 [CONTRIBUTING](CONTRIBUTING.md)。欢迎 Issue 与 PR——共创约定见 [minds-contribute 技能](skills/minds-contribute/SKILL.md)。

## 致谢

[Oh My Pi](https://github.com/can1357/oh-my-pi) 提供 Runtime；[liquid-glass](https://github.com/alphamerics/liquid-glass) 提供原生玻璃；[ui-moments](https://github.com/guanmo-ai/ui-moments) 启发了控件动效；[desktop-agent-ui](https://github.com/Ludi-Herry/desktop-agent-ui) 的工程规范启发了精细化门禁。完整清单见 [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.md)。

## 许可证

[MIT](LICENSE) © 2026 RiverSlumber
