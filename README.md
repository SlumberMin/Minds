<div align="center">

<img src="apps/desktop/src-tauri/icons/icon.png" width="80" alt="Minds" />

# Minds

**让 Agent 在项目里写代码，让你在同一个窗口里看清每一步。**

[下载桌面版](https://github.com/SlumberMin/Minds/releases/latest) · [让 Agent 安装](#让-agent-安装) · [快速上手](docs/guide/quick-start.md) · [参与开发](#参与开发)

[![稳定版](https://img.shields.io/github/v/release/SlumberMin/Minds?label=stable&color=1267dc)](https://github.com/SlumberMin/Minds/releases/latest)
[![三平台构建](https://img.shields.io/github/actions/workflow/status/SlumberMin/Minds/ci.yml?branch=main&label=CI)](https://github.com/SlumberMin/Minds/actions/workflows/ci.yml)
[![MIT 许可证](https://img.shields.io/badge/license-MIT-667085)](LICENSE)

</div>

Minds 是一款开源 AI 编程工作台，支持 Windows、macOS 和 Linux。打开本地文件夹，选一个模型，交给它一个具体问题。你可以展开它读过的文件，决定是否允许写入，再对照源码、Diff 和测试结果验收。

[![Minds 工作台实机截图。搜索 Design 标签相关历史，在同一窗口查看模型、审批模式和只读排查结论。](docs/images/workbench.webp)](docs/images/workbench.webp)

## 让 Agent 安装

把这句话发给能操作你电脑的 Agent。

```text
请帮我安装 https://github.com/SlumberMin/Minds 的最新稳定版。
```

**给安装 Agent** · 按 [scripts/install/README.md](scripts/install/README.md) 识别桌面系统，下载预编译版本，核对发布标签、提交和 SHA-256，再安装到当前用户目录。回复版本、校验结果、位置和启动方式。遇到已有版本冲突、系统提示或登录授权时交给用户决定。

整个过程无需安装 Rust 或 Bun。脚本面向首次安装，默认保留已有版本。你也可以[只校验安装包](scripts/install/README.md#固定版本或只校验)，或者自己下载。

## 下载

| 你的设备            | 在 [最新发行版](https://github.com/SlumberMin/Minds/releases/latest) 里选择 |
| ------------------- | --------------------------------------------------------------------------- |
| Windows 10 / 11 x64 | `-setup.exe` 或 `.msi`                                                      |
| macOS · Apple 芯片  | `.dmg`                                                                      |
| Linux x64           | `.AppImage` 或 `.deb`                                                       |

> 0.2.0 暂未签名，系统可能提示风险。请对照同平台 `manifest-*.txt` 核验 SHA-256。已有用户请先备份项目和应用数据，保留旧版安装包，再手动升级。[校验命令和首次配置](docs/guide/quick-start.md)

首次启动时，向导会检测 [Oh My Pi](https://github.com/can1357/oh-my-pi)（OMP）。缺少匹配版本时可选择自动下载。已有模型配置可以沿用，尚未配置时按向导运行 `omp setup`。服务商登录、模型费用与工具权限由你决定。

## 从一个漏掉的搜索结果开始

在示例项目 `orbit-notes` 里，一条笔记带有 `Design` 标签，搜 `design` 却找不到它。我们把这个问题交给 Windows 桌面版里的 **Muse Ember 1.1 Free**。

> 为什么搜 design 找不到带 Design 标签的笔记？只读检查 src/search.ts 和 tests/search.test.ts，用三句话说明原因、最小修复和验证方法。不要执行命令或改文件。

展开 `read`，可以看到它读了这两个文件。打开「工作区文件」，对照下方第 14 行就能复核判断。查询词和标题都转成了小写，标签仍保留着大写的 `D`。

[![工作区实机截图。左侧是文件树，上方有两条读取记录，下方的编辑器选中了漏掉大小写转换的第 14 行。](docs/images/workspace.webp)](docs/images/workspace.webp)

```diff
- || note.tags.some((tag) => tag.includes(term))
+ || note.tags.some((tag) => tag.toLowerCase().includes(term))
```

这轮对话只有两次读取。我们另在项目副本里执行 `bun test`，先复现了失败，再应用这行改动。两项测试都通过了，空查询也仍然只返回未归档的笔记。

## 用自己的项目试试

| 你想做什么           | 在 Minds 里怎么做                                                                                       |
| -------------------- | ------------------------------------------------------------------------------------------------------- |
| **理解陌生项目**     | 先让 Agent 只读梳理入口。展开工具记录，用 `Ctrl/Cmd+2` 对照源文件。                                     |
| **控制改动范围**     | 选择「写操作需审批」。收到请求时核对路径、命令和目的，决定是否批准。                                    |
| **判断任务是否完成** | 用 `Ctrl/Cmd+K` 打开「上下文面板」，在「执行」里核对目标、写入和检查依据。用改动卡看 Diff、运行检查。   |
| **回看旧版本**       | 打开文件的「历史」查看可恢复的快照。未识别的写入、外部命令和项目外文件可能没有快照，请保留 Git 与备份。 |
| **继续上次的工作**   | 搜索会话、查看分支。用「记住：…」提出偏好，确认后再写入记忆。                                           |
| **复用常用工具**     | 在「工具」里查看权限、发现 stdio MCP 工具、运行配方。用「追踪」核对已记录的耗时、错误和用量。           |

### 这一轮带给模型多少上下文

Minds 通过 OMP 官方接口为当前会话提供精简提示词。普通问答省去任务段，技能按需读取，项目指令仍由引擎加载。

在 Windows、OMP 19.6.0、空工作区和相同 67 个技能的对照中，展开后的系统消息从 **8,424** 降到 **1,148 token**。连同消息和工具定义计算，首轮从 **16,118** 降到 **8,712 token**。这是本地模拟请求的同口径计数，实际用量随模型、工具和项目变化。[测量方法与复现命令](docs/research/09-system-prompt-optimization.md)

## 隐私与数据边界

- Minds 不收集使用遥测。偏好、记忆、快照、追踪和日志保存在本地。分享诊断包前请检查内容。
- OMP 将模型请求及其中的项目上下文发送给你选择的服务商。下载引擎、安装能力、使用 MCP 或联网工具时也可能访问外部服务。
- 开启工具前请确认来源和权限。桌面自动化目前仅支持 Windows。可视化管道仍在实验阶段，暂不支持重启后继续执行。

## 参与开发

准备 Bun ≥ 1.4.4、Node.js 24、Rust stable 和 [Tauri 2 平台依赖](https://v2.tauri.app/start/prerequisites/)。想先看界面，可以用浏览器预览，内置的模拟运行时无需模型账号。

```sh
bun install --frozen-lockfile
bun run dev:web      # 浏览器预览
bun run dev          # 桌面开发模式
bun run check:all    # 提交前运行全部检查
bun run package:win  # 本机生成 MSI 和 NSIS
```

[贡献指南](CONTRIBUTING.md) · [架构](docs/architecture/README.md) · [设计](docs/design/README.md) · [评测与局限](eval/README.md) · [0.2.0 审计](docs/research/34-v0.2.0-release-audit.md) · [文档索引](docs/README.md)

欢迎带着复现步骤来[反馈问题](https://github.com/SlumberMin/Minds/issues)，也可以让 Agent 按[共创技能](skills/minds-contribute/SKILL.md)参与改进。

## 致谢

感谢 [Oh My Pi](https://github.com/can1357/oh-my-pi) 提供运行时、[liquid-glass](https://github.com/alphamerics/liquid-glass) 提供 Windows 原生玻璃效果，以及 [ui-moments](https://github.com/guanmo-ai/ui-moments) 和 [desktop-agent-ui](https://github.com/Ludi-Herry/desktop-agent-ui) 带来的设计与工程启发。

[MIT](LICENSE) © 2026 RiverSlumber · [第三方声明](THIRD-PARTY-NOTICES.md)
