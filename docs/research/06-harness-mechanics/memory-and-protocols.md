# 记忆体系与协议标准：OpenViking · claude-mem · Letta · TencentDB-Agent-Memory · A2A · MCP Apps · Agent Skills

> 这一篇收口两块最基础的东西：
>
> | 块       | 回答的问题                                     | 项目                                                            |
> | -------- | ---------------------------------------------- | --------------------------------------------------------------- |
> | **记忆** | Agent 怎么"记住"跨会话的东西，而且不污染上下文 | OpenViking、claude-mem、Letta、TencentDB-Agent-Memory、Acontext |
> | **协议** | 不同厂商的 Agent / 工具 / UI 怎么互操作        | A2A 1.0、MCP Apps、Agent Skills 开放标准                        |
>
> 证据等级：【本机】已克隆读源码/文档；【公开】官方 README/站点。

---

# 一、记忆体系

## 1.1 五个项目的共同趋势

先看结论：**记忆正在从"扁平向量堆"转向"分层 + 可读 + 可追溯"**。

| 项目                       | 存储                      | 分层方式                                                 | 可读性                        |
| -------------------------- | ------------------------- | -------------------------------------------------------- | ----------------------------- |
| **OpenViking**             | 未公开（托管用 VikingDB） | `viking://` 虚拟文件系统 + L0/L1/L2                      | **高**（Markdown 可读可编辑） |
| **claude-mem**             | SQLite + Chroma           | index / timeline / details 三级检索                      | 中                            |
| **Letta**                  | （代码在 letta-code）     | core / archival / recall                                 | 中                            |
| **TencentDB-Agent-Memory** | SQLite + sqlite-vec       | **L0 Conversation → L1 Atom → L2 Scenario → L3 Persona** | **高**（顶层是 Markdown）     |
| **Acontext**               | —                         | 自动把经验存成 **skill 文件**                            | **高**                        |

### 1.2 OpenViking：把记忆、知识、技能统一成一个文件系统

> `volcengine/OpenViking` · **43k stars** · AGPL-3.0（SDK/CLI/插件为 Apache-2.0）· 【本机】已克隆

#### 核心主张

> "one filesystem for everything an agent knows: knowledge, memory, and skills."

它明确反对"黑箱记忆"：

> "text goes in, embeddings come out, and nobody can see what was actually stored."

#### 架构：`viking://` 虚拟文件系统

| 路径                                | 内容                                                              |
| ----------------------------------- | ----------------------------------------------------------------- |
| `viking://resources/`               | 项目文档、仓库、网页                                              |
| `viking://user/{user_id}/memories/` | 用户偏好、经验（如 `preferences/writing_style`、`coding_habits`） |
| `viking://user/{user_id}/skills/`   | 技能目录（如 `search_code`、`analyze_data`）                      |
| `viking://user/{user_id}/peers/`    | 协作对象                                                          |

Agent 用**文件式命令**操作：`ls` / `tree` / `read` / `write` / `grep`（CLI：`ov ls` / `ov tree` / `ov find` / `ov grep` / `ov add-resource`）。

#### 三层加载（这是最值得抄的部分）

| 层              | 内容                           | 何时读   |
| --------------- | ------------------------------ | -------- |
| **L0 Abstract** | 一句话摘要，用于快速判断相关性 | 总是先读 |
| **L1 Overview** | 核心信息与使用场景，用于规划   | 相关时读 |
| **L2 Details**  | 完整原始数据                   | 必要时读 |

实现为每个目录下的 `.abstract.md` 与 `.overview.md`。

#### 两个检索命令与两种算法

- `find`：直接执行查询；
- `search`：从会话上下文**规划**检索路径。

底层算法：

- **TrieHI**：先用目录作用域缩小范围，再在向量空间排序（"Scope semantic search to a project or memory subtree instead of scanning a flat vector pool"）；
- **VikingRAG**：语义检索 + 文档结构，按"证据缺口"逐步展开相关目录段。

#### 会话提交与会话式记忆

> "Committing a session archives the conversation and **extracts memories as Markdown you can inspect, edit, and merge**."

这是关键：记忆是**可读可编辑的 Markdown**，不是 embedding。

#### 实测数据（README 自述）

| 指标                            | 结果                                   |
| ------------------------------- | -------------------------------------- |
| LoCoMo 准确率                   | 原生记忆 24–57% → **80–83%**           |
| 输入 token                      | 下降 **34.3–91.0%**                    |
| Experience memory（tau2-bench） | +6.87pp（retail）、+11.87pp（airline） |

#### 集成面

Claude Code、Codex、Cursor、TRAE、**OpenClaw**、**Hermes**、OpenCode、**pi**、DeerFlow、**DSH**、LangChain，外加 Python/Go/TS SDK 与 HTTP API。

> 它对 DSH、pi、Hermes 的适配说明：**"记忆层"正在变成跨 harness 的标准组件**。

## 1.3 claude-mem：索引 / 时间线 / 详情三级检索

> `thedotmack/claude-mem` · Apache-2.0 · 【本机】已克隆

#### 机制

- **旁路观察者**："runs a second agent beside it that takes notes while it works"；
- **按需注入**："next session starts with a short index of what matters, and pulls in the details only when it needs them"；
- **多 Agent 支持**：Claude Code、Codex、Cursor、OpenCode 等 15 个；部分（Copilot CLI、Goose、Roo、Warp、Zed）**只能搜索不能记录**。

#### 存储（源码核实）

| 组件       | 事实                                                                  |
| ---------- | --------------------------------------------------------------------- |
| SQLite     | `~/.claude-mem/claude-mem.db`，存 sessions / observations / summaries |
| Chroma     | 在 SQLite 关键词检索之上加**语义检索**                                |
| Worker     | `src/services/worker-service.ts`，**本地 HTTP 服务**（Bun）           |
| MCP server | `src/servers/mcp-server.ts`                                           |
| Skill      | `plugin/skills/mem-search/`                                           |

#### 三级检索工作流（核心设计）

| 步骤 | 工具               | 返回                     |
| ---- | ------------------ | ------------------------ |
| 1    | `search`           | 紧凑索引（带 ID）        |
| 2    | `timeline`         | 时间顺序上下文           |
| 3    | `get_observations` | 仅对选中的 ID 取完整详情 |

README 声称索引行"about a tenth the size of a full record"，约 **50–100 tokens vs 500–1000**。

> 这是"**先看目录、再看详情**"的经典实现，与 OpenViking 的 L0/L1/L2、Skills 的渐进披露完全同构。

## 1.4 Letta：状态化 Agent 的原点

> `letta-ai/letta`（原 MemGPT）· 代码已迁至 `letta-ai/letta-code` · 【本机】主仓库仅 README

#### 现状

主仓库 README 明确：

> 活跃代码库是 `letta-ai/letta-code`，包含 "the agent harness, interactive terminal UI, App Server, channels, and the runtime used by the desktop and web apps"。

安装：`npm install -g @letta-ai/letta-code`，`letta`（TUI）或 `letta server`（App Server）。

#### 定位

> "stateful agents with memory that can learn and improve over time."

它的历史意义大于当前细节：**MemGPT 是最早把"Agent 记忆"当作一等架构问题**的项目，提出了 core / archival / recall 三层记忆与"self-editing memory"。

> ⚠️ 本次未核实：core memory blocks、sleep-time compute、`.af` 文件格式、MCP 支持。README 已不覆盖这些，需读 `letta-code` 源码。**不要凭印象引用这些术语。**

## 1.5 TencentDB-Agent-Memory：L0–L3 语义金字塔 + Mermaid 画布

> `TencentCloud/TencentDB-Agent-Memory` · npm `@tencentdb-agent-memory/memory-tencentdb` · MIT · 【本机】已克隆

#### 三个"分层"

**(1) 短期上下文分层**

- 原始工具输出归档为 `refs/*.md`；
- 步骤摘要为 `jsonl`；
- 顶层是**轻量 Mermaid 画布**（用 Mermaid 语法编码任务状态）；
- Agent 读顶层，通过 `node_id` 向下钻取。

**(2) 长期个性化分层（语义金字塔）**

| 层                  | 内容                       |
| ------------------- | -------------------------- |
| **L0 Conversation** | 原始对话                   |
| **L1 Atom**         | 原子事实、偏好、约束、事件 |
| **L2 Scenario**     | 围绕项目/场景的知识块      |
| **L3 Persona**      | 长期画像、稳定模式         |

**(3) 技能生成分层**

执行轨迹 → 常见模式 → 可复用 **Skills / SOPs**。

#### 检索

`recall.strategy` 三选一：`keyword` / `embedding` / **`hybrid`**（BM25 + 向量 + **RRF 融合**）。

**分层检索**：日常用 L2/L3 快速引导上下文；需要具体事实时回落到 L1/L0。结果受**条数、字符预算、超时**三重限制。

#### 可追溯性

> 顶层符号（Persona / canvas）→ 中层索引（Scenario / jsonl）→ 底层原文（L0 / refs）

`node_id` 让 Agent 能 grep 到节点再取回原文，**压缩是可逆的**。

#### 配置与数据

- 默认 `"storeBackend": "sqlite"`（SQLite + sqlite-vec，零配置）；
- 数据在 `~/.openclaw/memory-tdai/`，含人类可读的 `persona.md`；
- 集成：**OpenClaw 插件** + **Hermes Gateway**（`:8420`）。

#### 实测（README 自述）

| 基准       | 变化                                  |
| ---------- | ------------------------------------- |
| WideSearch | 通过率 **+51.52%**，token **−61.38%** |
| SWE-bench  | **+9.93% / −33.09%**                  |
| AA-LCR     | **+7.95% / −30.98%**                  |

## 1.6 Acontext ⚠️ 已停止维护

> `memodb-io/Acontext` · **已停止维护**（转向 alook.ai）

README 顶部：

> **Acontext is no longer maintained.** We now focus on integrating agent self-learning into a shared workspace for people and agents.

它的理念仍值得记：**"Agent Skills as a Memory Layer"** —— 自动从 Agent 运行中捕获经验，存成**可读可编辑可共享的 skill 文件**。

> 这是本次调研中**第三个**停止维护的项目（前两个：Reasonix、Daytona）。**依赖选型先看维护状态**这条纪律再次被验证。

## 1.7 记忆组的六个结论

| #   | 结论                                               | 证据                                                                             |
| --- | -------------------------------------------------- | -------------------------------------------------------------------------------- |
| 1   | **记忆必须是可读、可编辑的文本**，不是纯 embedding | OpenViking、TencentDB、Acontext 都把顶层做成 Markdown                            |
| 2   | **分层 + 按需下钻**是共识                          | L0/L1/L2（OpenViking）、index/timeline/details（claude-mem）、L0–L3（TencentDB） |
| 3   | **压缩必须可逆**                                   | TencentDB 的 `node_id` 能回到原文                                                |
| 4   | **检索要混合**：关键词 + 向量 + 融合排序           | claude-mem（SQLite FTS + Chroma）、TencentDB（BM25 + vector + RRF）              |
| 5   | **记忆注入要有预算**                               | TencentDB 的条数/字符/超时三重限制                                               |
| 6   | **记忆层正在跨 harness 标准化**                    | OpenViking 同时适配 DSH / pi / Hermes / OpenClaw                                 |

---

# 二、协议标准

## 2.1 A2A 1.0

> `a2a-protocol.org` · 1.0 于 2026-03-12 发布 · 【公开】

### 定位（三协议分工）

业界已经形成清晰的三协议分工：

| 协议      | 作用                        |
| --------- | --------------------------- |
| **MCP**   | 给 Agent 工具与上下文       |
| **AG-UI** | 把 Agent 带到用户面前       |
| **A2A**   | **Agent 与 Agent 之间通信** |

### 状态

A2A 1.0 自称"production-ready standard for agent-to-agent communication"。

> ⚠️ 本次访问官网时页面重定向、正文不可达，因此**未核实** Agent Card / Task / Message / Artifact 的具体字段名与 1.0 变更项。若要实现，必须直接读规范正文，不要凭印象。

## 2.2 MCP Apps

> `modelcontextprotocol/ext-apps` · 规范 `2026-01-26` 标记 **Stable** · 【公开】

### 它做什么

MCP 的官方扩展：让 MCP server 提供**交互式界面**（图表、表单、仪表盘），在聊天客户端内渲染。

### 工作流

```
1. 工具定义：声明一个 ui:// 资源承载 HTML 界面
2. 工具调用：模型调用服务端工具
3. 宿主渲染：宿主取回资源，在 sandboxed iframe 中展示
4. 双向通信：宿主通过通知把工具数据推给 UI；UI 可通过宿主调用其他工具
```

### 关键点

| 点          | 说明                                                                    |
| ----------- | ----------------------------------------------------------------------- |
| 资源 scheme | 仅 `ui://`                                                              |
| 安全模型    | **sandboxed iframe**（README 未描述更细的权限系统）                     |
| 版本兼容    | "a 2.x View works in a 1.x host and a 2.x host renders 1.x Views"       |
| 包          | `@modelcontextprotocol/ext-apps`，子包 `/react` `/app-bridge` `/server` |

### 与 A2UI 的关系

|          | A2UI                      | MCP Apps                     |
| -------- | ------------------------- | ---------------------------- |
| UI 形式  | **结构化数据 + 原生组件** | **HTML in sandboxed iframe** |
| 安全边界 | 白名单组件（catalog）     | iframe 沙箱                  |
| 归属     | 独立协议                  | MCP 官方扩展                 |
| 适合     | 原生质感、强约束          | 快速接入第三方 UI            |

> **Minds 的判断**：两者都要支持，但**默认走 A2UI 式白名单组件**（原生、可控）；MCP Apps 作为"第三方扩展 UI"的开放通道。

## 2.3 Agent Skills 开放标准

> `agentskills/agentskills` · 【本机】已克隆

### 它把"渐进披露"正式写成了规范

> "A lightweight, open format for extending AI agent capabilities."

```
my-skill/
├── SKILL.md          # Required: metadata + instructions
├── scripts/          # Optional: executable code
├── references/       # Optional: documentation
├── assets/           # Optional: templates, resources
└── ...
```

### 三阶段加载（规范的原文）

| 阶段           | 行为                                                                                            |
| -------------- | ----------------------------------------------------------------------------------------------- |
| **Discovery**  | 启动时只加载每个技能的 **name 与 description**，"just enough to know when it might be relevant" |
| **Activation** | 任务匹配时，把完整 `SKILL.md` 读进上下文                                                        |
| **Execution**  | 按指令执行，可选执行脚本或按需加载引用文件                                                      |

> "Full instructions load only when a task calls for them, so agents can keep **many skills** on hand with only a small context footprint."

### 为什么这条重要

我们已经在多个项目里看到同一模式（Claude Code、ZCode、WorkBuddy、OpenViking、claude-mem、TencentDB）。**现在它有了独立的开放标准组织与治理文件**（`GOVERNANCE.md`、`MAINTAINERS.md`、`skills-ref`）。

> **对 Minds 的直接结论**：技能的目录结构与三阶段加载**应当严格遵循这个标准**，不要自定义。这样用户的技能可以跨产品复用。

---

# 三、对 Minds 的启示

## 3.1 记忆

| 结论                                                      | 落点                         | 优先级 |
| --------------------------------------------------------- | ---------------------------- | ------ |
| 记忆分层 + 按需下钻（L0/L1/L2 或 index/timeline/details） | `crates/memory`（Phase 3）   | **P1** |
| 记忆以 Markdown 为主，embedding 只做索引                  | 同上                         | **P1** |
| 压缩可逆（保留指向原文的 id）                             | 同上                         | P1     |
| 混合检索（FTS + 向量 + RRF）                              | 会话与记忆检索               | P1     |
| 注入预算（条数/字符/超时）                                | 同上                         | P1     |
| 不绑定某个记忆产品的 schema                               | 导出为 Markdown + 标准元数据 | P1     |

## 3.2 协议

| 结论                                             | 落点                         | 优先级 |
| ------------------------------------------------ | ---------------------------- | ------ |
| **技能格式严格遵循 Agent Skills 标准**           | `packages/skills`（Phase 4） | **P0** |
| 三阶段加载（discovery / activation / execution） | 技能加载器                   | **P0** |
| MCP Apps 作为第三方 UI 通道（iframe 沙箱）       | 渲染层（Phase 3–5）          | P2     |
| A2A 只在需要"Agent 互调"时评估                   | Phase 5 多 Runtime           | P3     |
| 不实现 AG-UI / A2A 的传输层（用 Tauri IPC）      | 借鉴事件模型即可             | —      |

## 3.3 一条贯穿的原则

**记忆与技能都应该是"用户可读、可编辑、可迁移"的文本资产。**

三家记忆产品（OpenViking / TencentDB / Acontext）不约而同把顶层做成 Markdown，Agent Skills 标准把技能定义成文件夹 + `SKILL.md` —— 这不是巧合，而是因为：

1. 用户需要能检查和修正 Agent 的"记忆"；
2. 文本能进版本控制、能 diff、能分享；
3. 不锁定在任何产品的数据库里。

> 这条原则应写进 Minds 的架构约束：**凡是"Agent 学到的知识"，都必须有一个人类可读的表示。**
