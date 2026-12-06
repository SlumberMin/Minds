# 生态、榜单与多 Runtime 范例

> 这一篇收口：谁在做"多 Runtime 编排"、浏览器该怎么做、以及哪些生态清单值得持续跟踪。也记录**哪些项目已经停止维护**，避免误选。
>
> 证据等级：【本机】已克隆读 README/源码；【公开】官方仓库。

---

## 一、Ouroboros：spec-first 的"Agent OS"

> `Q00/ouroboros` · MIT · PyPI `ouroboros-ai` · 【公开】

### 1.1 它解决什么

README 的一句话很扎心：

> "Most people find out they were unclear about three files into the review."

即：**Agent 太早开始写代码，目标本身没想清楚**。它的解法是把自己插在 Agent 前面，做"先想清楚、再验证"。

### 1.2 四步闭环

```
ask（问清）→ spec（写成 Seed）→ build（交给已有 Agent）→ check（逐条验收）
```

关键机制：

| 机制                        | 说明                                                              |
| --------------------------- | ----------------------------------------------------------------- |
| **Interview 模式**          | 不断追问直到需求无歧义                                            |
| **Seed**                    | 规格文档，含**可检查的验收标准**（checkable acceptance criteria） |
| **staged evaluation**       | 分阶段评估，不是最后一次性验收                                    |
| **budgeted evolution loop** | 有预算的迭代循环                                                  |
| **ambiguity gate**          | 歧义闸门：不清晰就不放行                                          |
| **shared MCP server**       | 多个 Agent 宿主共享同一份规格与验证                               |

### 1.3 最值得注意的一点

它**支持 14 个 Runtime**：Claude Code、Codex CLI、Gemini CLI、OpenCode、GitHub Copilot CLI、Kiro CLI，以及 **DeepSeek Harness**。

也就是说：**它不造 Agent，只做"规格 + 验证"这层，套在任何 Agent 外面。**

### 1.4 对 Minds 的启示

| 结论                                           | 落点                                                                           |
| ---------------------------------------------- | ------------------------------------------------------------------------------ |
| **规格与验证可以独立于 Runtime**               | 这与 Minds 的 Adapter 抽象完全同构；"验收标准"应是领域对象，不属于任何 Runtime |
| **歧义闸门**值得产品化：目标不清时先澄清再执行 | Phase 5 自动化工作流；也可前置到对话体验                                       |
| 验收标准要**可检查**，不能是散文               | `Goal` 类型应带 acceptance criteria 数组                                       |
| 多 Runtime 共享同一套规格                      | 印证 Adapter 设计的正确性                                                      |

> 这条与 [07 的 E4](07-mechanisms-to-adopt.md)（目标 + 独立 verifier）互相印证：多家都在收敛到"独立验证"。

---

## 二、ego-lite：人与 Agent 并行的浏览器

> `citrolabs/ego-lite` · MIT · 本机已安装（`~/.local/share/ego`，v0.6.4.31）· 【本机】

### 2.1 核心主张

README 对比得很清楚：

> Existing tools like browser-use and agent-browser are **a bridge to the browser, not a browser of their own**: they need a separate one to drive, your browser data rarely carries over intact, the connection is unstable, and **you and the agent end up fighting over control**.

ego lite 的答案：**一个浏览器，从设计上就给人和 Agent 共用**。

关键设计：

| 机制           | 说明                                                                        |
| -------------- | --------------------------------------------------------------------------- |
| **Spaces**     | Agent 在同一个浏览器内的**隔离工作区**里跑任务，用户在自己的 Space 继续浏览 |
| **不抢焦点**   | "no agent ever takes the browser away from you"                             |
| **真实登录态** | Agent 通过 `ego-browser` 能访问用户真实的登录与标签页                       |
| **更少 token** | 官方称自动化完成更快、token 更少                                            |

### 2.2 为什么这个设计重要

大多数 Agent 浏览器方案是 **CDP 桥接**：起一个 headless Chrome，接上去操作。问题：

1. 用户看不到，出问题难干预；
2. 登录态要重新过；
3. 用户和 Agent 抢同一个浏览器实例。

ego 的做法是**反过来**：浏览器本身支持多 Space，Agent 是一个"并行的用户"，而不是"外挂的驱动程序"。

### 2.3 对 Minds 的启示

| 结论                                             | 落点                                   | 优先级 |
| ------------------------------------------------ | -------------------------------------- | ------ |
| 浏览器能力应内置"人机并行"，而不是抢占           | Phase 5 的浏览器面板                   | P2     |
| Agent 的浏览上下文要隔离（Space / 独立 profile） | 同上                                   | P2     |
| 复用用户真实登录态是刚需，但必须显式授权         | 权限模型                               | P1     |
| `ego-browser` 以 **skill + CLI** 分发，而非仅 UI | 与 context7 的"skill / MCP 双形态"一致 | P1     |

> 值得注意：ego-lite 采用"**skill + CLI**"而不是"API 驱动"的分发方式，这与 context7 的判断一致 —— **给 Agent 的能力，最好以 Agent 自己能读懂的方式交付**。

---

## 三、已停止维护：Reasonix

> `esengine/DeepSeek-Reasonix` · MIT · **已于 2026-11-12 停止维护**（最后版本 v2.61.0）· 【本机】

README 顶部的警告：

> **Reasonix is no longer maintained as of 2026-11-12.** The final release is v2.61.0; there will be no further releases, fixes or issue triage.

它曾是一个不小的项目（有 Studio 2.x、npm 包、ACP 文档、扩展机制）。记录这条的价值是**避免误选**：调研时看到 star 数高，但它已经停止维护。

> 对 Minds 的意义：**依赖选型要看维护状态，不只看热度**。这也是 [ADR-0006](../process/adr/0006-engineering-standards.md) 里"以兼容性、稳定性和维护活跃度为依据"的具体体现。

---

## 四、Mastra：TypeScript 的 Agent 应用框架

> `mastra-ai/mastra` · YC W25 · 【本机】已克隆

### 4.1 定位

> "a framework for building AI-powered applications and agents with a modern TypeScript stack."

它的能力面很完整：模型路由（40+ Provider）、Agents、**Workflows（图式编排）**、Human-in-the-loop、Context management、MCP servers、evals、observability。

### 4.2 两个值得注意的点

**(1) Workflow 的 suspend/resume**

文档明确说：suspend 一个 agent 或 workflow，等用户输入或审批，再恢复；**用 storage 记住执行状态，可以无限期暂停**。

这与 Minds 的"审批挂在半空"问题直接相关：**工作流状态必须可持久化**，不能只存在内存里。

**(2) 它把自己定位成"集成层"**

明确说可与 Vercel AI SDK UI、CopilotKit 集成。即：它不试图占领前端，只做后端编排。

### 4.3 对 Minds 的启示

| 结论                                                              | 落点                                    |
| ----------------------------------------------------------------- | --------------------------------------- |
| 工作流要支持 suspend / resume + 持久化状态                        | Phase 5 自动化；`crates` 侧需要状态存储 |
| 图式编排（`.then()` / `.branch()` / `.parallel()`）比 YAML 更可读 | 工作流 DSL 设计                         |
| 不占领前端，只做编排                                              | 与 Minds 分层一致                       |

> 但 **Minds 不需要引入 Mastra**：OMP 已提供 Agent 运行时，Minds 只需要工作流这一层。借鉴其 suspend/resume 语义即可。

---

## 五、DS-Bot 与 Codex Taskboard：两个 DSH 生态范例

### 5.1 DS-Bot：把 DSH 变成"长期在线的 Bot 团队"【本机】

> `Fei2411/DS-Bot` · Apache-2.0 · 基于 DSH 0.2.2-rc.5 · 桌面应用 **或** DSH 插件

它的定位：

> turns DSH into a team of **long-lived bots** that you create, talk to and work with.

关键设计：

| 机制           | 说明                                               |
| -------------- | -------------------------------------------------- |
| 双形态         | 独立桌面应用 **或** DSH 插件 —— 同一份能力两种分发 |
| Bot 团队       | 多个长期存在的 Bot，有"Chief"角色协调，有群聊      |
| **一句话搭建** | 对 Chief 说一句话，它就把 Bot 与群聊配置好         |

> 对 Minds 的启示：**"Agent 长期存在"是与"会话"不同的产品形态**。Minds 若做多 Agent，需要区分「一次性会话」与「长期驻留的 Agent 实例」。双形态分发（独立应用 / 插件）也值得借鉴。

### 5.2 Codex Taskboard：一个 API，三种消费方【本机】

> `chuspeeism/dashi-taskboard` · **用 Tauri 构建**

README 第一句就说清了架构：

> A local-first issue board that runs in a browser and can be embedded in Codex through the standalone CDP launcher or its injection script. **The same HTTP API powers the React UI and the `taskctl` CLI used by the bundled Codex Skill.**

这是本次调研里**最值得照抄的架构决策之一**：

```
           ┌──────────────┐
           │  HTTP API    │
           └──────┬───────┘
      ┌───────────┼───────────┐
   React UI   taskctl CLI   Codex Skill
```

| 消费方        | 用途          |
| ------------- | ------------- |
| React UI      | 人看          |
| `taskctl` CLI | 脚本 / 终端用 |
| 内置 Skill    | **Agent 用**  |

**同一份能力，同时服务人和 Agent**。这正是 Minds 应该做的：任务板、工作区、技能这些能力，都应该有一个"人能用、Agent 也能调"的统一接口，而不是做两套。

存储细节也值得注意：SQLite 放在 `.data/taskboard.sqlite`，本地优先；端口固定 `127.0.0.1:47823`。

---

## 六、生态清单：值得持续跟踪的三个来源

### 6.1 awesome-ai-dev-tools

> 按每日 Star 增量排名的 AI 开发工具榜。

**价值**：发现"正在进行时"的项目。缺点：star 排名与工程质量无关（Reasonix 就是反例）。

**用法建议**：只看"新出现且连续多日上榜"的，再去核实维护状态与架构。

### 6.2 awesome-dsh-plugins

> DSH 插件与 Skills 生态（含 `dsh-pilot` 的条目）。

**价值**：判断 DSH 生态的**真实活跃度**与**插件边界在哪里**。dsh-pilot、dsh-workflow-boost 都在这类榜单里。

**用法建议**：观察"哪些能力被反复做成插件" —— 那些就是宿主缺失的能力，**Minds 应当内建**。

### 6.3 best-of-agent-harnesses

> Agent Harness 的分类与对比榜。

> ⚠️ 本次尝试访问返回 404（仓库可能改名或已删除），**未能核实**。若后续找到，应补入。

---

## 七、汇总

| 项目          | 价值                                       | 对 Minds 的取舍                      |
| ------------- | ------------------------------------------ | ------------------------------------ |
| **Ouroboros** | 规格 + 验收标准独立于 Runtime；歧义闸门    | **借鉴架构**，不引入                 |
| **ego-lite**  | 人机并行浏览器（Spaces）；skill + CLI 分发 | **借鉴设计**；若做浏览器能力优先考虑 |
| **Reasonix**  | 已停止维护                                 | **不采用**（记录以避坑）             |
| **Mastra**    | 工作流 suspend/resume + 持久化状态         | **借鉴语义**，不引入                 |
| awesome 榜单  | 发现新项目 / 判断生态缺口                  | **持续跟踪**                         |

### 三条可执行结论

1. **规格与验收标准应是 Minds 的领域对象**，不属于任何 Runtime —— 这直接支撑 [Runtime Adapter](../architecture/runtime-adapter.md) 的设计。
2. **工作流必须能持久化暂停**，否则审批与长任务无法可靠。
3. **浏览器能力优先做"人机并行"而非"接管"**，并复用真实登录态（在明确授权下）。
