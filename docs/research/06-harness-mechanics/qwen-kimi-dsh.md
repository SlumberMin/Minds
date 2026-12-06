# Qwen Code · Kimi Code · DeepSeek Harness

> 这三个项目的核心实现不在本机，以下内容来自官方仓库与官方文档。
>
> 证据等级：**【公开】** = 官方 README / 文档；【推断】= 基于公开描述的行为推断。所有机制名都保留了原文用词。

---

# 一、Qwen Code

> 来源：`QwenLM/qwen-code` 官方 README（原文自称 "The open-source AI coding agent for your terminal, editor, desktop, browser, and chat"）。

## 1. 定位与出身【公开】

- 源自 Google Gemini CLI v0.8.2，在 v0.1 后**停止同步上游、独立发展**。这是一个重要的路线选择：不跟上游漂移，而是把上游当起点。
- Node.js（`>=22.0.0`）实现，npm 包 `@qwen-code/qwen-code`，另有 TypeScript / Python / Java 三套 SDK。
- 覆盖面很广：终端、编辑器（VS Code / Zed / JetBrains）、桌面端、Web UI、IM 渠道（Telegram / 钉钉 / 微信 / 企业微信 / 飞书 / QQ / 邮件 / GitHub）。

## 2. 最值得吸收的机制

### 2.1 daemon + SSE：一个会话，多端接入【公开】

- `qwen daemon start|status|logs -f|stop`，常驻服务监听 `http://127.0.0.1:4170`，HTTP + SSE。
- `qwen serve --open` 提供 Web UI。
- 含义：**会话是服务端的，客户端只是视图**。浏览器、编辑器、SDK 可以同时接同一个活动会话。

> 对 Minds 的启示：这正是桌面工作台需要的模型 —— 不要把会话绑在 WebView 里，而要绑在 Rust 侧的会话槽位上（我们的 `crates/runtime` 已经是这个方向）。多窗口/多端接入是自然延伸，不用重做架构。
>
> 安全提醒：README 明说 daemon 默认"listens on loopback without bearer authentication"，共享主机需设 `QWEN_SERVER_TOKEN` 与 `--require-auth`。Minds 若做本地 HTTP 接口，必须默认带 token。

### 2.2 Agent Arena：同一任务多模型并行、隔离 worktree 对比【公开】

- 同一任务在**隔离的 Git worktree** 里用不同模型跑，并排比较，选优合并。
- 这是"多模型"的产品化形态：不是让用户猜哪个模型好，而是**让结果说话**。

### 2.3 Goals：独立 verifier + token 预算【公开】

- `/goal` 支持目标，**带独立 verifier**（不是让主 Agent 自己判断完成）与 token 预算。
- 与 ZCode 的 Goal Mode、OMP 的 goal 机制同源，但"独立 verifier"是更严格的做法。

### 2.4 Auto-Memory 与配置加载【公开】

- `QWEN.md` 与 `AGENTS.md` 自动加载；Auto-Memory 让 Agent 写笔记并在后续会话召回。
- 与 Claude Code 的 CLAUDE.md / Memory 同构，说明"项目级 Markdown 约定文件"已经跨家收敛。

### 2.5 审批模式谱系【公开】

`Plan Mode` → 每次调用确认 → 自动编辑 → 分类器驱动的 `Auto Mode` → `YOLO`。

> 这个五档谱系比 OMP 的四档（always-ask / always-ask-cached / write / yolo）多了"分类器驱动的自动模式"，即用一个小模型判断这次调用是否安全。值得在 Minds 的权限页里作为可选档位。

### 2.6 Skills 的自我进化【公开】

- 内置 `/review` `/batch` `/bugfix`；`/learn` **创建新技能**；`/curator` **维护技能**。
- 这是"技能库自我维护"的雏形：Agent 不只使用技能，还生产与整理技能。

### 2.7 隔离与并行【公开】

- `SubAgents`（独立上下文/工具集，前台或后台）、`Agent Teams`（实验性，leader + teammates 共享任务列表）、`Dynamic Workflows`（模型写 JavaScript 编排）、Git worktrees、Sandbox。

## 3. Qwen Code 的取舍

| 优点                            | 风险                           |
| ------------------------------- | ------------------------------ |
| 多端接入的统一会话模型          | daemon 默认无鉴权              |
| 多模型对比（Arena）有产品说服力 | Agent Teams / Arena 均为实验性 |
| 技能自生产 + 自维护             | 功能面极宽，认知负担高         |
| 审批模式谱系完整                | 分类器自动模式的判定透明度未知 |

---

# 二、Kimi Code（原 Kimi CLI）

> 来源：`MoonshotAI/kimi-cli` 官方 README。**注意：该仓库已归档（read-only），指向新版 Kimi Code CLI。**

## 1. 定位与实现【公开】

- Python 实现，PyPI 包 `kimi-cli`，相关包 `kosong`、`pykaos`、`kimi-sdk`；用 `uv` + `Makefile` 开发。
- 自带 Web UI（构建时用 Node 打包进 Python 包）。
- 能力：读写代码、执行 shell、搜索与抓取网页、MCP 工具、自主规划与调整。

## 2. 值得吸收的机制

### 2.1 Shell 模式切换（`Ctrl-X`）【公开】

- 在 Agent 界面里一键切到"直接执行 shell 命令"，不必离开产品。
- 已知限制：内置 `cd` 等命令尚不支持。
- 这是"终端与对话同屏"的具体交互形态，与 Minds 的"对话 + 终端面板"目标一致。区别是它做成了**模式切换**而非并列面板，更省屏幕。

### 2.2 ACP 集成【公开】

- `kimi acp` 启动 Agent Client Protocol，供 IDE 嵌入；配置键 `agent_servers`（`type` / `command` / `args`）。
- 与 OMP 的 `omp acp` 同一协议。说明 **ACP 已成为编辑器接入的事实标准**。

### 2.3 非破坏性迁移【公开】

- `kimi migrate` 把旧版 `~/.kimi/` 的 config、MCP、输入历史、会话迁到新结构；**旧数据只读、绝不修改或删除**。
- 这是一条产品级约束，值得写进 Minds 的迁移原则：任何格式升级都要保留旧数据可回退。

### 2.4 MCP 的三种传输【公开】

- `--transport http`（streamable HTTP）、`--auth oauth`、`--transport stdio`；`--mcp-config-file` 支持按会话临时挂载。
- 按会话挂载 MCP 是很实用的粒度：不同项目用不同工具集，不必改全局配置。

## 3. Kimi CLI 的取舍

| 优点                          | 风险                       |
| ----------------------------- | -------------------------- |
| 轻量、Python 生态、ACP 可嵌入 | 已归档，能力面较窄         |
| shell 模式切换交互简洁        | 无 skills / subagents 机制 |
| 非破坏性迁移                  | 依赖 Python 运行时         |

---

# 三、DeepSeek Harness（DSH）

> 来源：`deepseek-ai/deepseek-harness` 官方 README。**用户已有的 `dsh-workflow-boost` 插件底稿提供了远多于 README 的源码级细节，见 [dsh-workflow-boost.md](dsh-workflow-boost.md)。**

## 1. 架构：Everything is a plugin【公开】

- 核心是"一切皆插件"架构，底座是 **Cordis**（`cordiverse/cordis`，论文题为 _A Programming Paradigm for Spatiotemporal Composability_，arXiv 2608.25512）。
- 安装：`npx @deepseek-ai/dsh web`，默认 Web UI `http://127.0.0.1:3080`。
- 状态：developer preview，**明确会有 breaking changes**，附 `SAFETY.md`。

## 2. 用户底稿揭示的机制（【底稿】+ 源码级）

用户的插件底稿对 DSH 0.2.2-rc.1 做了 app.asar 级审计，这里只列产品级结论：

| 机制                           | 说明                                                                                                                                                                                              |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **持久会话事件**               | `turn/*`、`step/*`、`tool/call`、`tool/result`、`compaction/*` 是**持久会话事件**，不是同名 Cordis 事件；要观察需监听 `session/event` 再按 `event.type` 分派                                      |
| **只追加日志**                 | 会话是 append-only，`session.append(type, data, opts)`；只有 `system/message`、`user/message`、`assistant/message`、`tool/result` 等是产生模型可见历史的 `SurfaceEventType`，且必须带 `surfaceOp` |
| **系统提示词分区**             | `PromptSection { name, order, text }` 有序分段注册，重名抛错；`system-prompt/assemble` 事件可改写最终文本                                                                                         |
| **动态状态不进系统提示词**     | AGENTS.md、技能目录等易变内容走 user 角色的"运行时上下文快照"，每步刷新但不污染缓存前缀                                                                                                           |
| **压缩分层**                   | 原生 `compaction-tool-result-pruner`（压缩事务内清旧工具结果）→ `compaction-basic`（token 压力 + LLM 总结）                                                                                       |
| **原生目标/计划/工作流**       | `dsh-goal` + `dsh-goal-round-driver`、`dsh-plan-mode`、`dsh-workflow` / `dsh-tool-ralph`                                                                                                          |
| **子代理可以是另一个 harness** | `dsh-subagent` 支持本地 spawn/fork、ACP、DSH SDK，甚至 Codex、Claude Code 作为子代理                                                                                                              |

## 3. 对 Minds 最有价值的一条：子代理可以是别的 harness

DSH 允许把 Codex / Claude Code 当作子代理调用。这与 Minds 的 **Runtime Adapter** 抽象高度一致 —— 我们的适配器层天然支持"一个 Runtime 派生出另一个 Runtime 的子任务"。Phase 5 接入第二个 Runtime 时，应把"跨 Runtime 委派"作为首个验证场景。

## 4. 三家横向对比

| 维度     | Qwen Code                        | Kimi Code                     | DSH                                     |
| -------- | -------------------------------- | ----------------------------- | --------------------------------------- |
| 实现     | Node.js                          | Python                        | TS（Cordis）                            |
| 会话模型 | 服务端 daemon + SSE              | JSON / 本地文件（`~/.kimi/`） | append-only 持久事件日志                |
| 扩展模型 | Hooks + MCP + Skills + SDK       | MCP + ACP                     | Cordis 插件（一切皆插件）               |
| 多模型   | Agent Arena（worktree 隔离对比） | 单模型                        | 多 provider + 子代理可换 harness        |
| 权限     | 五档谱系（含分类器 Auto Mode）   | 未详述                        | permission presets + approval 事件      |
| 特有亮点 | 多端统一会话、技能自生产         | shell 模式切换、非破坏迁移    | 提示词分区、持久事件、跨 harness 子代理 |

## 5. 对 Minds 的启示

| #   | 启示                          | 来源                                            | 落点                        |
| --- | ----------------------------- | ----------------------------------------------- | --------------------------- |
| 1   | 会话归属 Rust 侧，UI 只是视图 | Qwen daemon                                     | 已符合；多窗口接入时复用    |
| 2   | 本地 HTTP 接口默认带 token    | Qwen 的反面教训                                 | `crates/runtime` 的本地服务 |
| 3   | 多模型 worktree 对比          | Qwen Arena                                      | Phase 5 多 Runtime 验证场景 |
| 4   | 目标要独立 verifier           | Qwen Goals                                      | 自动化工作流（Phase 5）     |
| 5   | 技能可由 Agent 创建与维护     | Qwen /learn /curator、WorkBuddy `agent_created` | Phase 4–5 技能体系          |
| 6   | 按会话挂载 MCP                | Kimi `--mcp-config-file`                        | Phase 4 MCP 管理            |
| 7   | 迁移必须非破坏、可回退        | Kimi migrate                                    | 写进迁移原则                |
| 8   | 跨 harness 子代理             | DSH                                             | Phase 5 适配器扩展验证      |
