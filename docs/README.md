# Minds 文档

> One Workspace. Many Minds.

## 怎么读

| 你想…                          | 去哪                                           |
| ------------------------------ | ---------------------------------------------- |
| 了解项目是什么、怎么跑起来     | [根 README](../README.md)                      |
| 请 Agent 代装桌面应用          | [Agent 安装说明](../scripts/install/README.md) |
| 下载安装、第一次使用、排错     | [快速上手](guide/quick-start.md)               |
| 看三个参考项目的研究结论       | [`research/`](research/)                       |
| 理解系统如何组织、目录怎么分类 | [`architecture/`](architecture/)               |
| 看设计语言与 token             | [`design/`](design/)                           |
| 看迁移计划、决策记录、工作日志 | [`process/`](process/)                         |
| 作为 AI 助手在本仓库工作       | [AGENTS.md](../AGENTS.md)                      |
| 提交代码前要知道的规范         | [CONTRIBUTING.md](../CONTRIBUTING.md)          |

## 目录

### `research/` 研究结论

| 文档                                                        | 内容                                                 |
| ----------------------------------------------------------- | ---------------------------------------------------- |
| [01 Oh My Pi Runtime 分析](research/01-oh-my-pi-runtime.md) | 架构、四个入口、RPC 协议、状态资产、官方 Rust 客户端 |
| [02 omp GUI 分析](research/02-omp-gui.md)                   | 技术栈、sidecar 集成、核心功能、工程质量             |
| [03 OMP Studio 分析](research/03-omp-studio.md)             | 技术栈、打补丁的 Runtime、工作区与交互设计           |
| [04 三项目对照](research/04-comparison-and-reuse.md)        | 技术栈对照、功能对照表、复用决策、迁移成本           |
| [05 技术债务与风险](research/05-tech-debt-and-risks.md)     | 继承债务、平台风险、目标栈风险、规范                 |

### `research/` 设计方案（2026-12）

| 文档                                                                         | 内容                                             |
| ---------------------------------------------------------------------------- | ------------------------------------------------ |
| [28 思考等级设计](research/28-thinking-levels-design.md)                     | 5 档 reasoning effort、存储位置、UI、数据流      |
| [29 用户共创 Skill](research/29-user-co-creation-design.md)                  | 让用户的 Agent 知道怎么改 Minds 代码并提 PR      |
| [30 UI 精细化改良](research/30-ui-refinement-plan.md)                        | 对照 desktop-agent-ui / GitUser-Ov 的改良清单    |
| [31 Intelligence 路线图](research/31-intelligence-infrastructure-roadmap.md) | 六 Phase 实施计划、现有基础对照、工作量估计      |
| [32 全面审计报告](research/32-comprehensive-audit.md)                        | 全仓审计发现、分批修复记录、未修复清单与发布状态 |
| [33 Nanolize 瘦身记录](research/33-nanolize-plan.md)                         | 复用与去重范围、逐轮量化及限制                   |
| [34 v0.2.0 发布前审计](research/34-v0.2.0-release-audit.md)                  | 阻断项、路线图兑现度、系统提示词与评测、放行条件 |

### `research/06-harness-mechanics/` 主流 Harness 机制

| 文档                                                                                 | 内容                                                                      |
| ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------- |
| [总览](research/06-harness-mechanics/README.md)                                      | 调研范围、证据分级、六个吸收方向                                          |
| [Claude Code](research/06-harness-mechanics/claude-code.md)                          | Skills 渐进披露、Subagent、Hooks、checkpoint                              |
| [Codex CLI](research/06-harness-mechanics/codex.md)                                  | app-server 协议、apply_patch、TurnContext、sandbox                        |
| [ZCode](research/06-harness-mechanics/zcode.md)                                      | 插件 manifest、node_repl 共享宿主、design 质量守门                        |
| [Hermes](research/06-harness-mechanics/hermes.md)                                    | SQLite+FTS5 检索、人设分层、懒加载工具                                    |
| [WorkBuddy](research/06-harness-mechanics/workbuddy.md)                              | 逐路径沙箱、四层人设、插件市场                                            |
| [Qwen Code · Kimi Code · DSH](research/06-harness-mechanics/qwen-kimi-dsh.md)        | 多端会话、Arena、ACP、一切皆插件                                          |
| [dsh-workflow-boost 案例](research/06-harness-mechanics/dsh-workflow-boost.md)       | 15 个模块与跨 harness 机制清单                                            |
| [dsh-pilot 桌面操作](research/06-harness-mechanics/dsh-pilot.md)                     | DPI 一致、交付尺寸契约、常驻 worker、风险分级                             |
| [上下文工程工具箱](research/06-harness-mechanics/context-engineering-toolbox.md)     | Repo Map、LLMLingua、代码图谱、文档时效                                   |
| [Agent-UI 协议](research/06-harness-mechanics/agent-ui-protocols.md)                 | AG-UI、A2UI、CopilotKit、assistant-ui                                     |
| [代码智能与工具](research/06-harness-mechanics/code-intel-and-tooling.md)            | Serena、Composio、ast-grep、tree-sitter、esbuild                          |
| [生态与多 Runtime](research/06-harness-mechanics/ecosystem-and-multi-runtime.md)     | Ouroboros、ego-lite、Mastra、DS-Bot、Taskboard                            |
| [记忆与协议](research/06-harness-mechanics/memory-and-protocols.md)                  | OpenViking、claude-mem、Letta、A2A、MCP Apps、Skills                      |
| [持久执行](research/06-harness-mechanics/durable-execution.md)                       | Temporal、DBOS、LangGraph                                                 |
| [沙箱与可观测性](research/06-harness-mechanics/sandbox-and-observability.md)         | E2B、Daytona、Langfuse、Phoenix、OpenLLMetry                              |
| [小工具：搜索与导出](research/06-harness-mechanics/small-tools-search-and-export.md) | 一个核心多形态、keyless 搜索、会话导出                                    |
| [平台级 SDK](research/06-harness-mechanics/platform-sdks.md)                         | DeerFlow、OpenAI、ADK、MAF、AgentCore、Cloudflare、BrowserSkill、FlowGram |
| [控制平面](research/06-harness-mechanics/control-planes.md)                          | T3 Code、ORCA、PASEO（多端 + ACP + 编排）                                 |
| [**07 可吸收机制总表**](research/07-mechanisms-to-adopt.md)                          | **汇总 + Minds 落点 + 优先级**                                            |

### `architecture/` 架构

| 文档                                                    | 内容                                             |
| ------------------------------------------------------- | ------------------------------------------------ |
| [架构总览](architecture/README.md)                      | 分层、依赖方向、目录分类规范、进程模型、IPC 约定 |
| [Runtime Adapter 设计](architecture/runtime-adapter.md) | 抽象层、OMP 适配器、审批分类、能力协商           |
| [关键实现要点](architecture/implementation-notes.md)    | 液态玻璃、事件泵背压、流式 Markdown 等难点思路   |

### `design/` 设计

| 文档                                          | 内容                                                                      |
| --------------------------------------------- | ------------------------------------------------------------------------- |
| [设计语言总纲](design/README.md)              | 原则、单色强调手段、排版、Glass 分层与降级、动效、主题、token、布局与导航 |
| [工艺规则](design/craft/anti-ai-slop.md)      | AI 味反模式、五种必做状态、动效纪律、无障碍基线等（第三方，Apache-2.0）   |
| [设计系统清单](design/design-system/minds.md) | token 平铺清单，供 design-lint 比对                                       |
| [第三方声明](design/attribution.md)           | 设计工具与 craft 规则的来源与许可                                         |

### `process/` 过程记录

| 文档                                  | 内容                                 |
| ------------------------------------- | ------------------------------------ |
| [迁移计划](process/migration-plan.md) | 分阶段、可执行；含前置条件与退出标准 |
| [ADR 索引](process/adr/README.md)     | 架构决策记录                         |
| [工作日志](process/work-log.md)       | 按日记录做了什么、发现了什么         |

## 约定

- 文档语言：中文；代码、标识符、命令保持原文。
- 文档只写长期有效的内容。临时状态写入工作日志，不写进架构文档。
- 改动架构时，同步更新 `architecture/` 下对应文档。
- 研究结论标注核实方式：**✔** 表示已直接阅读源码或官方文档核实。
