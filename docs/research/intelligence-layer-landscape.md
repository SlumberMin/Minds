# 智能层开源全景：上下文 · 评估 · 浏览器 · 代码智能 · 持久执行 · 安全 · 托管搜索

> 调研日期：2026-12-11。Minds 许可证：**MIT**（`LICENSE`，Copyright 2026 RiverSlumber）。
>
> 核实方式：许可证、主语言、最近推送时间来自 GitHub REST `GET /repos/{owner}/{repo}`（当日调用）；NOASSERTION 的仓库另读了 LICENSE 原文；crate 版本来自 crates.io API；规范类条目来自官方页面原文。**本文不写 stars 数**（未逐一核实）。凡写“未核实”的，表示本轮没有拿到一手证据。
>
> 与已有研究的关系：机制细节不在这里重复，只引用——
> [06/context-engineering-toolbox](06-harness-mechanics/context-engineering-toolbox.md)（Aider Repo Map 算法、LLMLingua、codebase-memory-mcp、context7）、
> [06/memory-and-protocols](06-harness-mechanics/memory-and-protocols.md)（OpenViking、claude-mem、Letta、MCP Apps、Agent Skills）、
> [06/code-intel-and-tooling](06-harness-mechanics/code-intel-and-tooling.md)（Serena、ast-grep、tree-sitter）、
> [06/durable-execution](06-harness-mechanics/durable-execution.md)（Temporal、DBOS、LangGraph）、
> [06/sandbox-and-observability](06-harness-mechanics/sandbox-and-observability.md)（Langfuse、Phoenix、OpenLLMetry）、
> [12](12-openhands-deep-research.md)（OpenHands）、[13](13-agent-trace-research.md)（Trace 与 OTel GenAI）、
> [20](20-context-compiler-design.md)（Context Compiler / Repo Map / 记忆）、[21](21-permission-sandbox-design.md)（权限与沙箱）、
> [07](07-mechanisms-to-adopt.md) A8 / B11–B15 / C 组。本文的增量是：**许可证与活跃度的当日核实、集成形态判断、Adopt/Extend/Compose/Build 决策**。

## 0. 判定口径

- **集成形态**：Rust 内嵌（crate 链接进 `crates/*`）／外部进程（sidecar、CLI）／MCP（作为 MCP server 交给 OMP）／仅借鉴思路。
- **许可证兼容性（相对 MIT 分发的桌面应用）**：MIT / Apache-2.0 / BSD 可内嵌（Apache-2.0 需保留 NOTICE，登记 `THIRD-PARTY-NOTICES.md`）；AGPL / BSL / ELv2 **不内嵌、不打包分发**，最多作为用户自行安装的外部服务或只借鉴思路。
- **决策**：Adopt＝原样采用；Extend＝采用后在其上加 Minds 层；Compose＝多个现成件组合；Build＝自研（可借鉴思路）。
- 规则约束（AGENTS.md）：OMP 已有的能力不重造；所有 OMP 之外的“智能层”放在 `crates/*` 或外部进程，UI 不感知具体实现。

## 1. 上下文与记忆

| 项目                                      | 许可证（核实）                     | 主语言                        | 最近推送                       |
| ----------------------------------------- | ---------------------------------- | ----------------------------- | ------------------------------ |
| OpenHands（已迁至 `OpenHands/OpenHands`） | MIT                                | TypeScript（GitHub 判定）     | 2026-12-11                     |
| Aider                                     | Apache-2.0                         | Python                        | **2026-05-22**（近半年无推送） |
| Continue                                  | Apache-2.0                         | TypeScript                    | 2026-12-09                     |
| Letta                                     | Apache-2.0（LICENSE 原文）         | GitHub 未返回主语言（未核实） | 2026-10-18                     |
| Mem0                                      | Apache-2.0                         | Python                        | 2026-12-09                     |
| Graphiti（Zep）                           | Apache-2.0                         | Python                        | 2026-12-10                     |
| OpenViking（火山引擎）                    | **AGPL-3.0**                       | Python                        | 2026-12-11                     |
| Microsoft FastContext                     | **仓库 404，论文已撤回**（见 1.8） | —                             | —                              |

### 1.1 OpenHands

- **解决**：通用软件工程 Agent 平台；对本组的价值在其上下文管理（事件流 + condenser）与卡死检测。
- **架构**：事件溯源的 EventLog + ConversationState，见 [12](12-openhands-deep-research.md) §2–3。
- **复用**：Python SDK，不可内嵌；只借鉴事件模型与 condenser 分层（已进 07 B1、C3）。
- **结论**：仅借鉴思路。替代：OMP 自带 compaction。

### 1.2 Aider repo map

- **解决**：用“符号定义 + 引用关系 + 个性化 PageRank”在有限 token 内给出仓库形状。
- **架构**：tree-sitter tags 查询 → 文件/符号图 → PageRank（权重系数见 07 A8）→ 按预算二分裁剪。
- **复用**：Python 实现不可内嵌；其 `queries/*.scm` tags 查询文件为 Apache-2.0，可**拷贝并登记**到 Rust 实现中（需保留版权声明）。
- **活跃度**：最近推送 2026-05-22，需视为放缓；算法已稳定，不影响借鉴。
- **结论**：Build（Rust 重写，见 [20](20-context-compiler-design.md) §4），复用查询文件。

### 1.3 Continue

- **解决**：IDE 内 Agent/补全；上下文侧有 context provider 插件化、代码库索引（嵌入 + 全文）。
- **复用**：TS、强依赖 IDE 扩展宿主，不宜内嵌；context provider 的“@ 引用即注入”交互可借鉴。
- **结论**：仅借鉴思路（上下文选择器 UI）。

### 1.4 Letta（原 MemGPT）

- **解决**：有状态 Agent；core memory block（常驻、可被 Agent 自改）+ archival/recall memory（外部检索）。
- **架构**：服务端（REST）+ 数据库；Agent 状态全在服务端，详见 06/memory-and-protocols §1.4。
- **复用**：作为外部服务可接，但它要求自己掌管 Agent 循环，与“OMP 是唯一 Runtime”冲突。
- **结论**：仅借鉴“记忆块 + 自编辑工具”模型。

### 1.5 Mem0

- **解决**：给任意 Agent 加长期记忆层：抽取 → 去重/更新/删除决策 → 向量（可选图）存储 → 检索。
- **复用**：Python 库 / 自托管服务，有官方 MCP 形态（OpenMemory，具体许可与现状未核实）。可作为可选外部 MCP。
- **兼容**：Apache-2.0 兼容；但需 Python 运行时与 LLM 调用，不进默认安装。
- **结论**：Compose 候选（用户自选的外部 MCP）；“ADD/UPDATE/DELETE/NOOP”记忆更新决策借鉴到 `crates/memory`。

### 1.6 Graphiti

- **解决**：时间感知知识图谱（双时间轴：事件发生时间 / 写入时间），适合“事实会变”的记忆。
- **架构**：Python；依赖图数据库（Neo4j / FalkorDB 等，完整列表未核实）；提供 MCP server。
- **兼容**：Apache-2.0 兼容；但图数据库依赖对桌面应用过重。
- **结论**：仅借鉴双时间轴与“事实失效而非删除”；可作为高级用户的外部 MCP。

### 1.7 OpenViking

- **解决**：把记忆、资源、技能统一为 `viking://` 文件系统，L0/L1/L2 分层下钻（见 07 B11）。
- **许可证**：**AGPL-3.0**（GitHub 当日核实）。与 MIT 分发的 Minds **不可内嵌或打包**；作为用户自行运行的独立服务调用也需谨慎评估网络交互条款。
- **结论**：仅借鉴思路（这一点比 06 研究时更明确，应在 07 B11 处补注许可证）。

### 1.8 Microsoft FastContext —— 如实说明

- 论文 arXiv:2606.14066（Microsoft 作者团队）：独立“仓库探索子代理”，并行只读工具调用，返回**文件路径 + 行区间**作为聚焦上下文；4B–30B 专用模型；摘要称 token 消耗最多降 60%、解决率最多 +5.5%。
- **现状**：论文 v4（2026-06-30）**已撤回**，理由“涉及产品 IP 问题，需重新审批”；论文引用的 `github.com/microsoft/fastcontext` 当日返回 **404**。
- 第三方封装：`Jakevin/fastcontext-agent-tools`（MIT，最后推送 2026-06-17）、`LIVELUCKY/fastcontext-integrations`（许可证 NOASSERTION，2026-06-18）。上游已删，模型权重的授权状态**未核实**，**不得依赖**。
- **结论**：仅借鉴思路——“探索与求解分离、只回传 file:line 引证”。OMP 的 `task` 子代理已能承载该模式（07 E1），Minds 只需提供“只读探索”Agent 定义模板。

### 1.9 本域推荐

**Build（借鉴 + 组合 Rust crate）**：`crates/repo-map`（tree-sitter + 自研 PageRank）与 `crates/memory`（Markdown 为主 + SQLite FTS5，向量可选）按 [20](20-context-compiler-design.md) 推进；Mem0 / Graphiti 作为可选外部 MCP 进 Compose 清单；OpenViking、FastContext 只借鉴。

## 2. 评估与可观测

| 项目                    | 许可证（核实）                    | 主语言                                      | 最近推送   |
| ----------------------- | --------------------------------- | ------------------------------------------- | ---------- |
| Langfuse                | MIT（`ee/` 等目录除外，另有许可） | TypeScript                                  | 2026-12-11 |
| Arize Phoenix           | **Elastic License 2.0**           | Python                                      | 2026-12-11 |
| Promptfoo               | MIT                               | TypeScript                                  | 2026-12-11 |
| Inspect AI（英国 AISI） | MIT                               | Python                                      | 2026-12-11 |
| OTel GenAI 语义约定     | Apache-2.0                        | 已迁至独立仓库 `semantic-conventions-genai` | 2026-12-11 |

### 2.1 Langfuse

- **解决**：LLM trace、成本、评分、prompt 管理、数据集评估。
- **架构**：Web + Worker + Postgres + ClickHouse + Redis + 对象存储（自托管组件清单以官方文档为准）；接收 OTLP。
- **复用**：服务过重，不内嵌；Minds 以 OTLP 导出即可对接用户自托管或云端实例。
- **许可**：核心 MIT 兼容；`ee/` 目录不得使用。
- **结论**：Compose（可选导出目标）；数据模型借鉴已在 [13](13-agent-trace-research.md) §2。

### 2.2 Arize Phoenix

- **解决**：本地优先的 trace 可视化 + 评估，OpenInference 语义。
- **许可**：**ELv2，非 OSI 开源**；禁止作为托管服务提供。Minds 不打包、不内嵌，只把它当用户可选的 OTLP 接收端。
- **结论**：Compose（可选导出目标），不做依赖。

### 2.3 Promptfoo

- **解决**：声明式（YAML）提示词/Agent 评测与红队测试，CLI + 本地 Web 报告。
- **复用**：Node CLI，可作为**开发期**工具评测 Minds 内置提示词与 Agent 定义，不进产品运行时。
- **结论**：Adopt（开发期工具，`devDependencies` 级别，进 CI 可选门禁）。

### 2.4 Inspect AI

- **解决**：评测框架：Task = Dataset + Solver + Scorer，支持 Agent、沙箱（Docker 等）、日志查看器。
- **复用**：Python，与产品无关；适合做“Minds 内置 Agent/Harness 的离线基准”。
- **结论**：Adopt（研究/评测期外部工具），与 Promptfoo 二选一或分工：Promptfoo 管提示词回归，Inspect 管 Agent 任务基准。

### 2.5 OpenTelemetry GenAI 语义约定

- **现状**：官网页面标注已迁移到独立仓库 `open-telemetry/semantic-conventions-genai`（Apache-2.0），内容含 GenAI client spans、agent spans、events、metrics、**MCP** 与各厂商约定，使用 Weaver 管理。
- **稳定性**：本轮未拿到当前稳定级别原文，**未核实**；按惯例视为仍在演进，Minds 需把属性名映射集中在一处。
- **Rust 侧**：`opentelemetry` / `opentelemetry-otlp` / `tracing-opentelemetry` crate（版本未核实）。
- **结论**：Adopt（作为 Trace 的唯一外部语义；内部存 SQLite，按需 OTLP 导出），与 [13](13-agent-trace-research.md) §4 一致。

### 2.6 本域推荐

**Adopt OTel GenAI 语义 + Build 本地 Trace（SQLite）+ Compose 导出到 Langfuse/Phoenix**；评测用 Promptfoo / Inspect 作开发期工具。

## 3. 浏览器

| 项目           | 许可证（核实） | 主语言     | 最近推送   |
| -------------- | -------------- | ---------- | ---------- |
| Playwright     | Apache-2.0     | TypeScript | 2026-12-11 |
| Playwright MCP | Apache-2.0     | TypeScript | 2026-12-10 |
| browser-use    | MIT            | Python     | 2026-12-09 |
| Playwriter     | MIT            | TypeScript | 2026-12-07 |

- **Playwright**：跨 Chromium/Firefox/WebKit 的自动化库；Node 为主，另有 Python/Java/.NET 官方绑定；Rust 无官方绑定（社区绑定状态未核实）。作为底座，不直接集成。
- **Playwright MCP**：把 Playwright 暴露为 MCP 工具，以**无障碍快照（accessibility tree）**而非截图驱动，确定性高、token 少。外部进程（`npx`）+ MCP，零代码集成。
- **browser-use**：Python Agent 框架，自带 LLM 循环，与“OMP 掌控 Agent 循环”冲突；作为 MCP/外部 Agent 可选。
- **Playwriter**：Chrome 扩展 + MCP，复用用户已登录的真实浏览器标签页（细节以其 README 为准，未逐项核实）。适合需要用户登录态的场景，但需要显式授权提示。
- **与 OMP 的关系**：OMP 已有 `browser` 工具（Puppeteer）与 browser-relay（04 §3）。Minds 不重造。
- **推荐**：**Compose**——默认用 OMP 内置 `browser`；在 MCP 管理页提供 Playwright MCP 一键配置（隔离 profile），Playwriter 作为“使用我的浏览器”的进阶选项，默认关闭。

## 4. 代码智能

| 项目                            | 许可证（核实）                                                             | 主语言                                            | 最近推送 / crate 版本                                       |
| ------------------------------- | -------------------------------------------------------------------------- | ------------------------------------------------- | ----------------------------------------------------------- |
| tree-sitter                     | MIT                                                                        | Rust（核心 C + Rust 绑定）                        | 推送 2026-12-11；crate `tree-sitter` 0.27.2（2026-11-07）   |
| ast-grep                        | MIT                                                                        | Rust                                              | 推送 2026-12-10；crate `ast-grep-core` 0.51.3（2026-11-16） |
| rust-analyzer                   | GitHub 判定 Apache-2.0（双许可情况未核实）                                 | Rust                                              | 2026-12-11                                                  |
| TypeScript（tsserver / 原生版） | Apache-2.0                                                                 | **Go**（GitHub 当前主语言，表明原生移植已是主线） | 2026-12-11                                                  |
| typescript-language-server      | LICENSE 含 vscode 部分 MIT 段落，整体为多段许可（NOASSERTION，全文未核实） | TypeScript                                        | 2026-12-10                                                  |
| `lsp-types` crate               | —                                                                          | Rust                                              | 0.97.0，**最后更新 2024-06**                                |
| `tower-lsp` crate               | —                                                                          | Rust                                              | 0.20.0，**最后更新 2023-08**                                |

- **tree-sitter**：增量解析器；Rust 内嵌，各语言 grammar 为独立 crate（许可证逐个登记）。Repo map、符号大纲、结构化 diff 的底座。**Adopt**。
- **ast-grep**：基于 tree-sitter 的结构化搜索/改写，YAML 规则。两种形态：内嵌 `ast-grep-core`（Rust，MIT）或外部 `sg` CLI / MCP。**Adopt**（内嵌用于内部分析；给 Agent 用则走 CLI/MCP，见 06/code-intel-and-tooling §3）。
- **LSP（rust-analyzer / tsserver）**：精确的定义/引用/诊断。作为**外部进程**按工作区懒启动；Minds 做 LSP 客户端而不是服务端，因此 `tower-lsp`（服务端框架、且已停更）不需要；`lsp-types` 只取类型定义，停更风险可接受或改用自定义 serde 类型。Serena 已证明“LSP 作为 Agent 工具”可行（06 §1）。
- **Aider repomap 实现**：见 1.2；Rust 版用 tree-sitter `tags` 查询 + 自研 PageRank（`petgraph` 可选，版本未核实）。
- **推荐**：**Compose**——tree-sitter + ast-grep 内嵌做“快而粗”的结构层，LSP 外部进程做“慢而准”的语义层，二者统一到一个符号接口；Repo map 算法 Build。

## 5. 持久执行

| 项目                                                             | 许可证（核实）                               | 主语言              | 最近推送                |
| ---------------------------------------------------------------- | -------------------------------------------- | ------------------- | ----------------------- |
| Temporal Server                                                  | MIT                                          | Go                  | 2026-12-11              |
| Temporal Rust SDK（原 `sdk-core`，已迁至 `temporalio/sdk-rust`） | MIT                                          | Rust                | 2026-12-11              |
| LangGraph（Py / JS）                                             | MIT / MIT                                    | Python / TypeScript | 2026-12-11              |
| Restate Server                                                   | **BSL 1.1**（禁止作为公开 Restate 平台服务） | Rust                | 2026-12-11              |
| Restate Rust / TS SDK                                            | MIT / MIT                                    | Rust / TS           | 2026-12-11 / 2026-12-10 |
| `rusqlite`                                                       | —                                            | Rust                | 0.44.0（2026-12-10）    |

- **Temporal**：外部编排服务 + 确定性 Workflow 回放（06/durable-execution §2）。对单机桌面应用过重（需常驻服务与持久库）。仅借鉴“确定性 + 活动重试 + 事件历史”。
- **LangGraph checkpointer**：每个 super-step 存图状态快照，支持中断/人审/时间旅行；Python/JS，不可内嵌。借鉴“按步 checkpoint + thread_id 恢复”。
- **Restate**：Rust 写的单二进制持久执行引擎，日志驱动。服务端为 **BSL 1.1**：Minds 内部使用不属“公开 Restate 平台服务”，但**打包分发 BSL 二进制**仍需法务确认（未核实），默认不选。
- **Rust 轻量方案（推荐）**：SQLite（`rusqlite`，WAL）事件溯源——`runs`、`steps`（幂等键、状态、输入哈希、输出）、`events` 只追加表；崩溃后按事件重放到最后完成的 step，副作用 step 遵守 07 C10“非幂等不静默重试”。与 OMP 的 JSONL 会话日志并列：OMP 管对话，Minds 管工作流/后台任务（[18](18-background-task-design.md)）。
- **推荐**：**Build**（SQLite 事件溯源 + 幂等 step），借鉴 Temporal/DBOS/LangGraph 的语义；结论应进 ADR（06/durable-execution §5 已列待决项）。

## 6. 安全

### 6.1 OWASP Top 10 for LLM Applications 2025（官方页当日核实编号）

LLM01 Prompt Injection · LLM02 Sensitive Information Disclosure · LLM03 Supply Chain · LLM04 Data and Model Poisoning · LLM05 Improper Output Handling · LLM06 Excessive Agency · LLM07 System Prompt Leakage · LLM08 Vector and Embedding Weaknesses · LLM09 Misinformation · LLM10 Unbounded Consumption。

对 Minds 的映射：LLM01/06 → 审批与权限维度（[21](21-permission-sandbox-design.md)）；LLM02/07 → 日志与 Trace 脱敏、密钥不进上下文；LLM03 → MCP/Skill 来源校验与清单；LLM05 → Markdown/HTML 渲染消毒、命令不拼接；LLM08 → 记忆检索按项目隔离；LLM10 → 预算与超时（07 B15）。

### 6.2 OWASP Agentic

官方站点当日存在两份文档：**“Agentic AI – Threats and Mitigations”** 与 **“OWASP Top 10 for Agentic Applications for 2026”**（页面标题核实）。**条目内容本轮未读取，未核实**；落地前需逐条对照 21 号文档补一张映射表。

### 6.3 MCP 官方安全最佳实践 + 授权规范（draft，当日核实章节）

- 安全最佳实践章节：Confused Deputy · Token Passthrough（禁止透传）· SSRF（含针对授权服务器）· State Handle Hijacking · **Local MCP Server Compromise** · OAuth 授权 URL 校验 · 代理场景下的 stdio 传输安全 · Mix-Up 攻击 · Localhost Redirect URI 冒充 · CIMD 信任策略 · Scope 最小化。
- 注意：draft 标注 **Dynamic Client Registration 自协议版本 `2026-07-28` 起弃用**。
- 授权规范要点：MCP server 是 OAuth 2.1 资源服务器、client 是 OAuth 2.1 客户端；必须 PKCE；必须实现 RFC 9728（Protected Resource Metadata）发现；client 必须用 RFC 8707 `resource` 参数（规范 URI）；server 必须校验 token **audience 为自己**；client 须记录并校验 `issuer`；refresh token 保密存储。
- **Minds 落点**：作为 MCP 宿主的配置 UI，本地 stdio server 安装前展示完整命令并要求确认（对应 Local Server Compromise）；OAuth 凭据存 OS 钥匙串；不替用户放行（AGENTS.md 规则 4）。若 OMP 自身承担 MCP OAuth，则 Minds 只做展示与确认，不重复实现。
- **MCP 规范许可**：正从 MIT 迁移到 Apache-2.0，文档 CC-BY-4.0（LICENSE 原文）。

### 6.4 本域推荐

**Adopt 标准（OWASP LLM 2025、MCP 安全与授权）作为验收清单 + Build 映射与检查**：不引入安全“产品”，把条目落进权限、审批、渲染、Trace 脱敏的测试用例。

## 7. 代码托管搜索 API

| 平台             | 当日核实                                                        | 要点                                                                                                                                                                                                                                                                                                         |
| ---------------- | --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| GitHub REST      | 官方文档                                                        | 搜索类：认证 **30 次/分钟**、未认证 **10 次/分钟**；**code search 必须认证且 10 次/分钟**；每次搜索最多 **1000** 条结果；查询 ≤256 字符、≤5 个 AND/OR/NOT；最多扫描 4000 个仓库；超时返回 `incomplete_results: true`；code search 仅默认分支、文件 <384 KB。核心 API 未认证 60 次/小时（`/rate_limit` 实测） |
| GitHub GraphQL   | `/rate_limit` 实测                                              | 未认证 `graphql.limit = 0`，**必须认证**；点数制具体额度本轮未核实                                                                                                                                                                                                                                           |
| Gitee OpenAPI v5 | `GET /api/v5/search/repositories?q=` 未认证返回 **200**         | 文档页（swagger，doc_version 5.4.93）存在；认证用 `access_token`；限流数值**未核实**                                                                                                                                                                                                                         |
| GitCode          | `api.gitcode.com/api/v5/search/repositories` 未认证返回 **401** | 有 v5 风格路径且需 token；文档页抓取失败（前端渲染），与 Gitee 兼容程度、限流**未核实**                                                                                                                                                                                                                      |
| GitLab           | 文档页存在（Search API）                                        | `GET /search?scope=…`（projects/issues/blobs 等）；blobs/代码搜索对高级搜索的依赖与限流**本轮未读到原文，未核实**                                                                                                                                                                                            |
| Gitea            | 仓库 MIT、Go、活跃（2026-12-11）                                | `/api/v1/repos/search` 为常见端点，本轮**未核实**；自托管实例的限流由部署方配置                                                                                                                                                                                                                              |

- **推荐**：**Build 一个 `crates/forge-search` 适配层**（trait：`search_repos / search_code / search_issues` + 能力声明 + 限流器），按平台实现；GitHub 先行，Gitee/GitCode 共用 v5 风格实现再按差异分支。令牌走 OS 钥匙串；客户端侧按响应头（GitHub `x-ratelimit-*`）自适应退避；code search 无令牌时在 UI 明示不可用而不是静默降级。也可 Compose 官方 GitHub MCP server（许可证未核实）给 Agent 使用。

## 8. 总表：各能力域决策

| 能力域              | 决策                        | 采用 / 组合对象                                                | 理由                                                                                            |
| ------------------- | --------------------------- | -------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| Repo map / 仓库形状 | **Build**                   | tree-sitter（MIT）+ Aider 查询文件（Apache-2.0，登记）         | 算法简单且已源码核实；Python 实现不可内嵌；需与 Context Compiler 预算联动                       |
| 仓库探索子代理      | **Build（模板）**           | OMP `task`                                                     | FastContext 上游已撤；思路由 OMP 子代理即可承载                                                 |
| 长期记忆            | **Build + Compose**         | SQLite FTS5（`rusqlite`）；可选 Mem0 / Graphiti MCP            | 用户可读可改的 Markdown 为主；外部记忆服务依赖 Python/图库，只作可选；OpenViking 为 AGPL 仅借鉴 |
| Trace / 可观测      | **Adopt + Build**           | OTel GenAI 语义（Apache-2.0）+ 本地 SQLite                     | 标准语义保证可导出；本地存储保证离线与隐私                                                      |
| 可观测后端          | **Compose**                 | Langfuse（MIT 核心）、Phoenix（ELv2）                          | OTLP 导出即可，不打包任何一方                                                                   |
| 评测                | **Adopt（开发期）**         | Promptfoo（MIT）、Inspect AI（MIT）                            | 成熟、与产品运行时解耦                                                                          |
| 浏览器              | **Compose**                 | OMP `browser`、Playwright MCP（Apache-2.0）、Playwriter（MIT） | 能力已在 Runtime，MCP 零代码扩展                                                                |
| 结构化代码分析      | **Adopt**                   | tree-sitter、ast-grep-core（MIT，Rust 内嵌）                   | Rust 原生、活跃、许可宽松                                                                       |
| 语义代码智能        | **Compose**                 | rust-analyzer、TypeScript 语言服务（外部进程）                 | LSP 是事实标准；Minds 只做客户端                                                                |
| 持久执行            | **Build**                   | SQLite 事件溯源 + 幂等 step                                    | Temporal 过重、LangGraph 非 Rust、Restate 服务端 BSL                                            |
| 安全基线            | **Adopt 标准 + Build 检查** | OWASP LLM 2025、OWASP Agentic（待细读）、MCP 安全/授权规范     | 标准是验收清单，不是依赖                                                                        |
| 托管平台搜索        | **Build 适配层**            | GitHub / Gitee / GitCode / GitLab / Gitea API                  | 各家限流与认证差异大，需统一 trait 与限流器                                                     |

### 待办（进工作日志 / ADR，不另建文档）

1. 07 B11 补注 OpenViking 为 AGPL-3.0，仅借鉴。
2. 持久执行选型写 ADR（SQLite 事件溯源 vs 外部引擎）。
3. 细读 OWASP Agentic 两份文档，补进 21 号文档的威胁映射。
4. 补核：OTel GenAI 稳定级别、GitLab blobs 搜索条件、Gitee/GitCode 限流、Gitea 搜索端点、typescript-language-server 全文许可。

## 9. 来源

- 仓库元数据：`https://api.github.com/repos/{owner}/{repo}`（2026-12-11 调用），涉及 [OpenHands](https://github.com/OpenHands/OpenHands)、[Aider](https://github.com/Aider-AI/aider)、[Continue](https://github.com/continuedev/continue)、[Letta](https://github.com/letta-ai/letta)、[Mem0](https://github.com/mem0ai/mem0)、[Graphiti](https://github.com/getzep/graphiti)、[OpenViking](https://github.com/volcengine/OpenViking)、[Langfuse](https://github.com/langfuse/langfuse)、[Phoenix](https://github.com/Arize-ai/phoenix)、[Promptfoo](https://github.com/promptfoo/promptfoo)、[Inspect AI](https://github.com/UKGovernmentBEIS/inspect_ai)、[semantic-conventions-genai](https://github.com/open-telemetry/semantic-conventions-genai)、[Playwright](https://github.com/microsoft/playwright)、[Playwright MCP](https://github.com/microsoft/playwright-mcp)、[browser-use](https://github.com/browser-use/browser-use)、[Playwriter](https://github.com/remorses/playwriter)、[tree-sitter](https://github.com/tree-sitter/tree-sitter)、[ast-grep](https://github.com/ast-grep/ast-grep)、[rust-analyzer](https://github.com/rust-lang/rust-analyzer)、[TypeScript](https://github.com/microsoft/TypeScript)、[typescript-language-server](https://github.com/typescript-language-server/typescript-language-server)、[Temporal](https://github.com/temporalio/temporal)、[Temporal sdk-rust](https://github.com/temporalio/sdk-rust)、[LangGraph](https://github.com/langchain-ai/langgraph)、[LangGraph.js](https://github.com/langchain-ai/langgraphjs)、[Restate](https://github.com/restatedev/restate)、[Restate sdk-rust](https://github.com/restatedev/sdk-rust)、[MCP 规范仓库](https://github.com/modelcontextprotocol/modelcontextprotocol)、[Gitea](https://github.com/go-gitea/gitea)
- crates.io：[tree-sitter](https://crates.io/crates/tree-sitter)、[ast-grep-core](https://crates.io/crates/ast-grep-core)、[lsp-types](https://crates.io/crates/lsp-types)、[tower-lsp](https://crates.io/crates/tower-lsp)、[rusqlite](https://crates.io/crates/rusqlite)
- FastContext：[arXiv:2606.14066（已撤回）](https://arxiv.org/abs/2606.14066)、[HF Papers](https://huggingface.co/papers/2606.14066)、[Jakevin/fastcontext-agent-tools](https://github.com/Jakevin/fastcontext-agent-tools)、[LIVELUCKY/fastcontext-integrations](https://github.com/LIVELUCKY/fastcontext-integrations)、[Reddit 讨论](https://www.reddit.com/r/LocalLLaMA/comments/1uji3q9/notes_on_microsofts_fastcontext_and_a_small_sweqa/)
- 可观测：[OTel GenAI（迁移说明页）](https://opentelemetry.io/docs/specs/semconv/gen-ai/)
- 安全：[OWASP LLM Top 10](https://genai.owasp.org/llm-top-10/)、[Agentic AI Threats and Mitigations](https://genai.owasp.org/resource/agentic-ai-threats-and-mitigations/)、[Top 10 for Agentic Applications 2026](https://genai.owasp.org/resource/owasp-top-10-for-agentic-applications-for-2026/)、[MCP Security Best Practices](https://modelcontextprotocol.io/specification/draft/basic/security_best_practices)、[MCP Authorization](https://modelcontextprotocol.io/specification/draft/basic/authorization)
- 托管搜索：[GitHub Search REST](https://docs.github.com/en/rest/search/search)、[GitHub Rate limit](https://docs.github.com/en/rest/rate-limit/rate-limit)、[Gitee API v5](https://gitee.com/api/v5/swagger)、[GitCode OpenAPI](https://gitcode.com/docs/openapi/guide/)、[GitLab Search API](https://docs.gitlab.com/api/search/)
