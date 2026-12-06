# 平台级 Agent SDK 与四个专项项目

> 这批 10 个项目分两类：
>
> | 类               | 项目                                                                                             | 特点                          |
> | ---------------- | ------------------------------------------------------------------------------------------------ | ----------------------------- |
> | **大厂平台 SDK** | DeerFlow、OpenAI Agents、Google ADK、Microsoft Agent Framework、AWS AgentCore、Cloudflare Agents | 定义"生产级 Agent 平台"的构成 |
> | **专项能力**     | Tencent BrowserSkill、Alibaba Mobile-Agent、Anthropic Managed Agents、FlowGram                   | 各解决一个具体问题            |
>
> 证据等级：【本机】已克隆读 README/源码；【公开】官方站点。

---

# 一、六个平台 SDK 的定位差异

先把六家放在一张表里，看它们各自押注什么：

| 项目                          | Stars | 押注                               | 一句话                                              |
| ----------------------------- | ----- | ---------------------------------- | --------------------------------------------------- |
| **DeerFlow 2.0**              | 86k   | **长时程 SuperAgent**              | sub-agents + memory + sandboxes + skills 的编排     |
| **OpenAI Agents**             | 31k   | **轻量多 Agent 框架**              | Agents / Handoffs / Guardrails / Sessions / Tracing |
| **Google ADK**                | 22k   | **图式工作流运行时**               | code-first，模型无关，多语言                        |
| **Microsoft Agent Framework** | 183*  | **.NET + Python 企业级**           | 图模式（顺序/并发/handoff/群组）                    |
| **AWS AgentCore**             | 785   | **托管基础设施**                   | runtime / memory / auth / tools 全托管              |
| **Cloudflare Agents**         | 6.2k  | **Durable Objects 上的持久 Agent** | 按用户/会话/房间裂变，空闲休眠                      |

\* Microsoft 仓库 star 少是因为发布较新（Go SDK 在独立仓库），并非项目不正式 —— 有 MS Learn 文档、PyPI `agent-framework`、NuGet `Microsoft.Agents.AI`。

---

## 1.1 DeerFlow 2.0：长时程 SuperAgent

> `bytedance/deer-flow` · MIT · **86k stars** · 【本机】

### 定位

> "an open-source **super agent harness** that orchestrates **sub-agents**, **memory**, and **sandboxes** to do almost anything — powered by **extensible skills**."

关键事实：**2.0 是 ground-up rewrite，与 v1 无共享代码**（v1 在 `1.x` 分支）。

### 架构要素

| 要素                | 作用            |
| ------------------- | --------------- |
| **sub-agents**      | 分解任务        |
| **memory**          | 跨会话记忆      |
| **sandboxes**       | 隔离执行        |
| **skills**          | 可扩展能力      |
| **message gateway** | 多入口（IM 等） |

### 对 Minds 的价值

DeerFlow 的定位与 Minds **高度重叠**（都是"harness + skills + subagents + sandbox"）。它证明了：

1. **"长时程任务"是一个真实且巨大的需求**（86k stars 与 GitHub Trending #1）；
2. **sandbox 与 skill 是标配**，不是可选；
3. 它的姊妹项目 **LLM Space** 值得注意 —— "one desktop tool to prototype agent ideas, **inspect each harness step, replay failures**, and benchmark performance"。

> **LLM Space 正是 Minds 想做的事的简化版**：桌面化的 harness 调试器。建议单独研究。

---

## 1.2 OpenAI Agents SDK：最清晰的概念清单

> `openai/openai-agents-python` · MIT · 31k stars · 【本机】

### 核心概念（官方原文列出 10 项）

| #   | 概念                           | 含义                                               |
| --- | ------------------------------ | -------------------------------------------------- |
| 1   | **Agents**                     | LLM + instructions + tools + guardrails + handoffs |
| 2   | **Sandbox agents**             | 预配置容器，面向**长时程**工作                     |
| 3   | **Realtime agents**            | `gpt-realtime-2.1` 的语音 Agent                    |
| 4   | **Voice agents**               | STT → agent workflow → TTS 管道                    |
| 5   | **Agents as tools / Handoffs** | 委派给其他 Agent                                   |
| 6   | **Tools**                      | 函数、MCP、托管工具                                |
| 7   | **Guardrails**                 | 输入/输出安全校验                                  |
| 8   | **Human in the loop**          | 人类介入机制                                       |
| 9   | **Sessions**                   | 自动对话历史管理                                   |
| 10  | **Tracing**                    | 内置运行追踪                                       |

### 三个值得抄的判断

**(1) "Agents as tools" 与 "Handoffs" 是两种不同的委派**

- **Agents as tools**：子 Agent 是一个工具，父 Agent 保留控制权；
- **Handoffs**：控制权转移给另一个 Agent。

这两者常被混为一谈，但语义完全不同。Minds 的 Agent 管理应区分。

**(2) Guardrails 是框架内置的**

输入/输出校验不是"用户自己接"，而是框架的一等概念。这与 OMP 的审批机制互补：**Guardrails 管内容安全，审批管动作权限**。

**(3) 命名就叫 "Sandbox agents"**

"面向长时程工作的容器化 Agent"是一个独立的 Agent 类型。这说明业界已经把"跑得久的 Agent"当成单独问题。

---

## 1.3 Google ADK：图式工作流 + A2A

> `google/adk-python` · Apache-2.0 · 22k stars · 【本机】

### 定位

> "code-first Python framework for building, evaluating, and deploying sophisticated AI agents"

关键事实：

- 支持 **Java / Kotlin / Go / TypeScript** 多语言（各有独立仓库）；
- **model-agnostic、deployment-agnostic、compatible with other frameworks**；
- 核心是 **Workflow Runtime：graph-based execution engine**。

### 与 A2A 的关系

ADK 是 Google 推动 A2A 协议的**参考实现**。虽然本仓库 README 未直接提 A2A，但两者的组合是官方推荐路径：**用 ADK 建 Agent，用 A2A 让 Agent 互联**。

### 对 Minds 的启示

| 结论                              | 说明                    |
| --------------------------------- | ----------------------- |
| "代码优先 + 图式运行时"是主流选择 | 与 LangGraph、MAF 一致  |
| 多语言 SDK 各自独立仓库           | 避免单仓库膨胀          |
| 模型无关是可移植性的前提          | 与 Runtime Adapter 同源 |

---

## 1.4 Microsoft Agent Framework：企业级图模式

> `microsoft/agent-framework` · MIT · 【本机】

### 定位

> "an open, multi-language framework for building **production-grade** AI agents and multi-agent workflows in **.NET and Python**"（Go SDK 独立）

### 五类图模式（官方列出）

| 模式                    | 含义     |
| ----------------------- | -------- |
| **sequential**          | 顺序     |
| **concurrent**          | 并发     |
| **handoff**             | 移交     |
| **group collaboration** | 群组协作 |
| 图式自定义              | 自由组合 |

### 它强调的四个非功能属性

> "care about **durability, restartability, observability, governance**, or human-in-the-loop control"

这是本轮调研里**唯一把"治理（governance）"列为一等公民**的平台。对 Minds 的意义：

- durability / restartability → 见 [durable-execution.md](durable-execution.md)
- observability → 见 [sandbox-and-observability.md](sandbox-and-observability.md)
- **governance** → Minds 的权限与审计（Phase 4）

---

## 1.5 AWS AgentCore：把"运行时"做成托管服务

> `aws/bedrock-agentcore-sdk-python` · Apache-2.0 · 【本机】

### 定位

> "Python SDK for **transforming any AI agent into a production-ready application**. Framework-agnostic primitives for **runtime, memory, authentication, and tools** with AWS-managed infrastructure."

### 四个原语

| 原语               | 说明         |
| ------------------ | ------------ |
| **runtime**        | 托管执行环境 |
| **memory**         | 托管记忆     |
| **authentication** | 身份与授权   |
| **tools**          | 工具接入     |

关键词：**framework-agnostic**。它不要求你用某个 Agent 框架，只提供"生产化所需的基础设施"。

### 对 Minds 的启示

这恰好是 Minds 想做的事情的**云版本**：

| AWS AgentCore  | Minds                    |
| -------------- | ------------------------ |
| runtime        | `crates/runtime`（本地） |
| memory         | `crates/memory`（本地）  |
| authentication | 用户自己的凭据           |
| tools          | MCP + 内置工具           |

> 差别在"本地 vs 托管"。但**四个原语的划分是合理的**，可作为 Minds 的能力分层参考。

---

## 1.6 Cloudflare Agents：持久对象上的 Agent

> `cloudflare/agents` · MIT · 6.2k stars · 【本机】

### 定位

> "Agents are **persistent, stateful execution environments** for agentic workloads, powered by Cloudflare **Durable Objects**."

### 最独特的一点：裂变模型

> "You can run **millions** of them — **one per user, per session, per game room** — each costs nothing when inactive. Agents **hibernate when idle and wake on demand**."

这是"Agent 即持久对象"的极端形态：

| 特性                       | 含义         |
| -------------------------- | ------------ |
| 每用户/会话/房间一个 Agent | 天然多租户   |
| 空闲休眠、按需唤醒         | 成本模型友好 |
| 状态、存储、生命周期自带   | 无需自己管   |

### 对 Minds 的启示

桌面应用不需要"百万 Agent"，但**"空闲休眠 + 按需唤醒"**这个语义值得借鉴：

- 长期不用的会话，其 Runtime 进程应被回收；
- 再次打开时按需重启并恢复状态。

这与 [07 的 B5](07-mechanisms-to-adopt.md)（会话索引）和 Phase 2 的"预热进程"策略相关。

---

# 二、四个专项项目

## 2.1 Tencent BrowserSkill：浏览器人机协作的最佳设计

> `Tencent/BrowserSkill` · **Rust** · 10.9k stars · 【本机】

### 定位

> "Your agent. Your browser. One connection. **Turn the browser you already use into a workspace for your AI agent.**"

### 三个关键设计

**(1) Agent Window：独立窗口，不抢你的**

> "Work stays visible in a separate **Agent Window**, and you can take over when needed."

不是"接管你的标签页"，而是**开一个 Agent 专属窗口**，你随时能看、能接管。

**(2) 显式借用与归还标签页**

> "Existing tabs can be **explicitly borrowed and returned** when the task ends."

这是本轮看到的最干净的人机资源共享模型：

| 普通方案              | BrowserSkill            |
| --------------------- | ----------------------- |
| Agent 操作你的标签页  | Agent 有自己窗口        |
| 你俩抢同一个标签      | **显式借用 → 用完归还** |
| 不知道 Agent 在干什么 | 窗口可见，可接管        |

**(3) 复用已有登录态**

> "using your **existing logins**"

这与 ego-lite、mcp-web-llm 一致，但 BrowserSkill 把"如何安全地共享"做成了显式协议。

### 对 Minds 的价值

**这是 Minds 浏览器能力的首选参考。** 比 ego-lite 的 Space 更细粒度（标签页级借用/归还），而且是 Rust 实现，与 Minds 技术栈一致。

| 结论                             | 落点                  | 优先级 |
| -------------------------------- | --------------------- | ------ |
| Agent 用独立窗口，不接管用户窗口 | 浏览器面板（Phase 5） | P2     |
| 标签页显式借用 + 归还            | 同上                  | P2     |
| Rust 实现可参考架构              | 同上                  | P2     |

## 2.2 Alibaba Mobile-Agent：GUI Agent 家族

> `X-PLUG/MobileAgent`（Tongyi Lab）· 9.4k stars · 【本机】

### 定位

"Mobile-Agent: The Powerful GUI Agent Family"，当前版本 **Mobile-Agent-v3.5**，配套模型 **GUI-Owl-1.5**。

### 特点

| 项                 | 说明                    |
| ------------------ | ----------------------- |
| 面向**移动端** GUI | 手机/桌面 GUI 操作      |
| 模型 + Agent 一体  | GUI-Owl 是专用视觉模型  |
| 在线 demo          | ModelScope / 阿里云百炼 |
| API 可用           | 百炼上的 `gui-plus`     |

### 对 Minds 的价值

Minds 是桌面应用，移动端 GUI Agent 不是核心场景。但它的**"专用 GUI 理解模型"**路线值得关注：如果通用视觉模型在坐标定位上不够准，专用模型是一个选项。

> 参考 [dsh-pilot](dsh-pilot.md) 的坐标契约 —— 两者解决同一类问题（GUI 定位精度），但路线不同：dsh-pilot 靠工程（DPI + 刻度 + 缩放契约），Mobile-Agent 靠模型。

## 2.3 Anthropic Managed Agents

> 【公开】Anthropic 的托管 Agent 服务

### 说明

这是 Anthropic 的**商业服务**（托管 Agent），而非开源项目。本机与公开仓库中没有可核实的实现细节。

社区已出现围绕它的工具（如 `posse` 是 "A web UI for Anthropic Managed Agents"）。

### 对 Minds 的启示

它代表一种**产品形态选择**：

| 形态               | 代表                                    | 特点                           |
| ------------------ | --------------------------------------- | ------------------------------ |
| 托管 Agent 服务    | Anthropic Managed Agents、AWS AgentCore | 供应商跑 Agent，你调 API       |
| 本地 Agent Runtime | OMP、Minds                              | 用户自己的机器跑，数据不出本地 |

Minds 明确站在**本地**一侧。这既是差异化，也是约束：**必须自己解决 runtime / memory / auth / tools 四件事**（正好是 AWS AgentCore 的四个原语）。

> ⚠️ 未核实：Anthropic Managed Agents 的具体 API、定价、能力边界。若要做竞品分析，需读官方文档。

## 2.4 FlowGram：工作流可视化框架（字节）

> `bytedance/flowgram.ai` · 8.6k stars · 【本机】

### 定位

> "a composable, **visual**, easy-to-integrate, and extensible **workflow development framework** & toolkit… help developers build **AI workflow platforms** faster and simpler."

内置：**flow canvas、节点配置表单、变量作用域链、现成物料**（LLM / Condition / Code Editor 等）。

### 最值得注意的：FlowGram Desktop

> "FlowGram Desktop is a **native Agent workspace** for macOS and Windows. Build, run, debug, and reuse workflows through **conversation and a visual canvas**."

它的四个能力正好对应 Minds 的工作流需求：

| 能力         | 说明                                                          |
| ------------ | ------------------------------------------------------------- |
| **Build**    | 聊天里描述任务，然后在画布上精修节点/条件/并行/汇合/循环      |
| **Debug**    | 单节点测试、查看输入输出、回看执行路径与**历史快照**          |
| **Reuse**    | 发布版本化工作流给 **HTTP 与 MCP 消费者**，或从其他工作流调用 |
| **Organize** | 项目制管理、导入导出、中英文、明暗主题                        |

### 对 Minds 的价值

**这是本轮最接近 Minds 目标形态的项目之一**（Tauri/Electron 桌面 + 聊天 + 画布 + 工作流）。它证明了：

1. **"对话 + 画布"双模式**是可行的（不是二选一）；
2. 工作流应能**发布为 HTTP / MCP 供其他消费者调用**（又是 E17）；
3. **执行路径与历史快照**是调试的核心。

| 结论                            | 落点    |
| ------------------------------- | ------- |
| 工作流 UI 用"对话 + 画布"双模式 | Phase 5 |
| 工作流可发布为 MCP 工具         | Phase 5 |
| 单节点测试 + 历史快照           | Phase 5 |

---

# 三、这批项目揭示的三个趋势

## 3.1 平台 SDK 正在收敛为同一组原语

六家平台 SDK 的能力清单高度重合：

| 原语               | DeerFlow | OpenAI         | ADK | MAF | AgentCore | Cloudflare |
| ------------------ | -------- | -------------- | --- | --- | --------- | ---------- |
| Agent 定义         | ✓        | ✓              | ✓   | ✓   | ✓         | ✓          |
| 工具 / MCP         | ✓        | ✓              | ✓   | ✓   | ✓         | ✓          |
| 子 Agent / Handoff | ✓        | ✓              | ✓   | ✓   | —         | ✓          |
| 记忆               | ✓        | Sessions       | ✓   | ✓   | ✓         | ✓          |
| 沙箱               | ✓        | Sandbox agents | —   | —   | runtime   | —          |
| 追踪               | ✓        | Tracing        | ✓   | ✓   | ✓         | ✓          |
| 人工介入           | ✓        | ✓              | ✓   | ✓   | —         | ✓          |
| 持久执行           | —        | —              | ✓   | ✓   | ✓         | ✓（DO）    |

**结论：这八项就是"生产级 Agent 平台"的完整清单。** Minds 应按此自检，缺哪项补哪项。

## 3.2 "沙箱"与"持久"成了标配

- 三家明确提供 sandbox（DeerFlow、OpenAI Sandbox agents、AgentCore runtime）；
- 三家强调持久/可恢复（ADK、MAF、Cloudflare 的 Durable Objects）。

这与 [durable-execution.md](durable-execution.md) 的结论一致：**长时程任务必须能恢复**。

## 3.3 桌面形态重新被重视

- **FlowGram Desktop**：原生 Agent workspace（macOS/Windows）
- **DeerFlow 的 LLM Space**：桌面化 harness 调试器
- **Tencent BrowserSkill**：Rust + 桌面浏览器协作
- **Microsoft MAF**：.NET 桌面生态

这说明：**"本地桌面 Agent 工作台"不是落后形态，而是正在成为主流选项之一**。Minds 的方向是对的。

---

# 四、对 Minds 的启示汇总

| #   | 结论                                              | 落点                  | 优先级 |
| --- | ------------------------------------------------- | --------------------- | ------ |
| 1   | 按"八项原语"自检平台完整性                        | 架构评审              | **P1** |
| 2   | Agent 用独立窗口，标签页显式借用/归还             | 浏览器能力（Phase 5） | P2     |
| 3   | "Agents as tools" 与 "Handoffs" 要区分            | Agent 管理（Phase 3） | P1     |
| 4   | Guardrails（内容）与审批（动作）是两层            | 安全模型（Phase 4）   | P1     |
| 5   | 工作流用"对话 + 画布"双模式                       | 工作流（Phase 5）     | P2     |
| 6   | 工作流可发布为 MCP 工具                           | Phase 5               | P2     |
| 7   | 空闲休眠 + 按需唤醒（Runtime 进程回收）           | 会话管理（Phase 2）   | P1     |
| 8   | 研究 DeerFlow 的 LLM Space（桌面 harness 调试器） | 后续调研              | P2     |

## 明确不采用

| 项                                 | 原因                                     |
| ---------------------------------- | ---------------------------------------- |
| 引入任何一家平台 SDK               | Minds 的 Runtime 是 OMP，不是 Python SDK |
| 托管 Agent 服务（AWS / Anthropic） | 与"本地优先"定位冲突                     |
| Mobile-Agent 的移动端模型          | 非桌面场景                               |
