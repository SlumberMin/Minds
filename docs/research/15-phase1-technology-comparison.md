# Phase 1：开源项目技术对照表

> 2026-12-10 · 基于四个方向的深度源码研究，综合提取对 Minds 有价值的設計、可复用模式和不适用的部分。
> 详细研究：[Goose](11-goose-deep-research.md) · [OpenHands](12-openhands-deep-research.md) · [Agent Trace](13-agent-trace-research.md) · [assistant-ui](14-assistant-ui-research.md)

---

## 1. 总对照表

| 项目             | 研究模块                       | 优秀设计                                                                                                          | 可借鉴思想                                                                    | 不适合 Minds 的部分                                                                               | 优先级 |
| ---------------- | ------------------------------ | ----------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- | ------ |
| **Goose**        | oi-kit 状态机 + Operation 组合 | Agent 执行循环由可组合 Operation 管道驱动；工具审批是独立 Operation（`yielded()` 暂停）                           | Operation 组合模式；结构化事件枚举 `AgentEvent`；MCP `available_tools` 白名单 | Electron（Minds 用 Tauri）；ACP 协议层（Tauri 直接 Rust 侧运行）；Python/Kotlin 绑定              | P0-P1  |
| **OpenHands**    | Event 类型层级 + 执行状态机    | 11 态 `AgentState` 枚举（含 rate_limited, awaiting_confirmation）；LLM 事件 vs 内部事件分离；Append-only EventLog | 执行状态机编译期保证；Pause/Resume API；前端按 conversation 隔离状态          | Docker Workspace（OMP 已提供执行环境）；Agent Server/WebSocket（Tauri IPC 替代）；Python Pydantic | P0-P1  |
| **OTel GenAI**   | 语义约定                       | Span 类型分类（agent/generation/tool/retrieval）；属性命名标准（`gen_ai.*`）                                      | 仅采用命名约定，不引入 SDK；Agent span 层级模式                               | SDK 依赖（桌面应用不需要 collector）；规范仍在 Development                                        | P0     |
| **Langfuse**     | Observation 类型系统           | 10 种 Observation 类型；Session → Trace → Observation 层级；单表存储优化查询                                      | 类型化 span 载荷；Scoring 系统                                                | 服务端架构（ClickHouse + Postgres）；不可嵌入桌面                                                 | P1     |
| **Phoenix**      | OpenInference 约定             | 瀑布时间线可视化；Span 树视图；Session 级对话视图                                                                 | 可视化模式；OTLP 互操作                                                       | Python 服务端；不可嵌入桌面                                                                       | P1     |
| **assistant-ui** | Thread 树模型 + 行级虚拟化     | Thread 是树（`parentId`）；虚拟化行而非消息；Parts-based 消息结构；工具调用状态生命周期                           | 完整组件库（Minds 有自己的设计系统）；Runtime 抽象（Minds 有 OMP contract）   | HIGH                                                                                              |

---

## 2. 按 Minds 缺口提取的可操作建议

### 缺口 1：Agent Trace（最大缺口）

**来源：** OTel GenAI + Langfuse + Phoenix + OpenHands

| 建议                                                       | 来源                   | 优先级 | 工作量 |
| ---------------------------------------------------------- | ---------------------- | ------ | ------ |
| 定义 Trace/Span 数据模型（Rust + TypeScript）              | OTel + Langfuse        | P0     | 中     |
| SQLite 存储（traces + spans + span_content 三表）          | 自建                   | P0     | 中     |
| 10 种 SpanKind（含 Minds 特有的 `Approval`）               | OTel + Langfuse + 自建 | P0     | 低     |
| OMP translate 层埋点（每个 turn/tool/model 调用产出 span） | OpenHands              | P0     | 中     |
| 瀑布时间线 UI                                              | Phoenix + Langfuse     | P1     | 高     |
| Trace 列表 + Span 详情面板                                 | Phoenix                | P1     | 中     |
| 内容引用系统（大 payload 走 span_content 表）              | 自建                   | P2     | 低     |
| Scoring 系统（质量评分附加到 trace/span）                  | Langfuse               | P3     | 中     |

**关键决策：** 仅采用 OTel 属性命名约定，不引入 OTel SDK。存储用 SQLite（零配置、单文件、桌面完美适配）。

### 缺口 2：执行状态机与后台任务

**来源：** Goose + OpenHands

| 建议                                                   | 来源      | 优先级 | 工作量 |
| ------------------------------------------------------ | --------- | ------ | ------ |
| 定义 11 态执行状态枚举（Rust，编译期保证）             | OpenHands | P1     | 低     |
| Operation 组合模式（Runtime Adapter 演进为可组合管道） | Goose     | P1     | 高     |
| Pause/Resume API（长任务暂停、恢复、取消）             | OpenHands | P2     | 中     |
| Append-only EventLog（不可变事件 + 增量持久化）        | OpenHands | P2     | 中     |
| 前端按 conversation 隔离 Zustand store                 | OpenHands | P1     | 低     |

### 缺口 3：对话 UI 改进

**来源：** assistant-ui

| 建议                                                         | 来源         | 优先级 | 工作量 |
| ------------------------------------------------------------ | ------------ | ------ | ------ |
| 行级虚拟化（`@tanstack/react-virtual`，虚拟化行而非消息）    | assistant-ui | P1     | 高     |
| 消息分支树模型（`parentId` per message）                     | assistant-ui | P1     | 中     |
| Parts-based 消息结构（text/tool-call/reasoning/image/file）  | assistant-ui | P1     | 中     |
| 工具调用状态生命周期（running → requires-action → complete） | assistant-ui | P1     | 低     |
| "留收据" UX（审批决策后显示决策记录而非控件）                | assistant-ui | P2     | 低     |
| `content-visibility: auto` CSS 优化                          | assistant-ui | P2     | 低     |
| 生成式 UI 词汇表（Agent 组合交互组件）                       | assistant-ui | P3     | 高     |

### 缺口 4：MCP 与能力管理增强

**来源：** Goose

| 建议                                           | 来源  | 优先级 | 工作量 |
| ---------------------------------------------- | ----- | ------ | ------ |
| MCP `available_tools` 白名单（限制工具暴露面） | Goose | P1     | 低     |
| 环境变量黑名单（防止 secret 泄露）             | Goose | P1     | 低     |
| Session 恢复（基于 metadata 的状态恢复）       | Goose | P2     | 中     |
| 子 Agent 系统（建模为 Operation/Stream）       | Goose | P3     | 高     |

---

## 3. 统一实施路线图

基于四份研究的综合建议，按依赖关系排序：

### 第一阶段：基础设施（P0-P1）

| 任务                                    | 来源            | 产出                                            |
| --------------------------------------- | --------------- | ----------------------------------------------- |
| Agent Trace 数据模型 + SQLite 存储      | OTel + Langfuse | `crates/agent-trace/` + `packages/agent-trace/` |
| OMP translate 层埋点                    | OpenHands       | 每个 turn/tool/model 自动产出 span              |
| 执行状态枚举（Rust）                    | OpenHands       | `ExecutionState` enum，11 态                    |
| 前端 conversation store 隔离            | OpenHands       | 按 sessionId 隔离 Zustand store                 |
| MCP 安全增强（白名单 + 环境变量黑名单） | Goose           | 更安全的 MCP 集成                               |

### 第二阶段：可视化与交互（P1）

| 任务                 | 来源               | 产出                                |
| -------------------- | ------------------ | ----------------------------------- |
| 瀑布时间线 UI        | Phoenix + Langfuse | Trace 可视化组件                    |
| 行级虚拟化           | assistant-ui       | `@tanstack/react-virtual` 集成      |
| 消息分支树模型       | assistant-ui       | `parentId` 分支 + BranchPicker      |
| Parts-based 消息结构 | assistant-ui       | 消息内容从扁平文本演进为 Parts 数组 |
| 工具调用状态生命周期 | assistant-ui       | 改进 tool-call-item 渲染            |

### 第三阶段：丰富化（P2）

| 任务                       | 来源         | 产出                     |
| -------------------------- | ------------ | ------------------------ |
| Pause/Resume API           | OpenHands    | 长任务暂停/恢复/取消     |
| "留收据" UX                | assistant-ui | 审批决策后显示记录       |
| `content-visibility: auto` | assistant-ui | 屏外消息性能优化         |
| Trace 搜索/过滤/导出       | OTel         | Trace 管理 UI            |
| Session 恢复增强           | Goose        | 基于 metadata 的状态恢复 |

### 第四阶段：高级功能（P3）

| 任务               | 来源         | 产出                             |
| ------------------ | ------------ | -------------------------------- |
| 子 Agent 系统      | Goose        | 子 Agent 建模为 Operation/Stream |
| 生成式 UI 词汇表   | assistant-ui | Agent 可组合的交互组件集         |
| Scoring 系统       | Langfuse     | 质量评分附加到 Trace             |
| Operation 组合模式 | Goose        | Runtime Adapter 演进为可组合管道 |

---

## 4. 明确不做的事项

| 事项                         | 原因                                     |
| ---------------------------- | ---------------------------------------- |
| 引入 OTel SDK                | 桌面应用不需要 collector，仅采用命名约定 |
| 引入 ClickHouse/PostgreSQL   | SQLite 足够，零配置                      |
| 替换现有对话状态机           | 补充而非替换，Parts 模型渐进演进         |
| 引入 Electron                | Tauri 更轻量，已是既定技术栈             |
| 引入 ACP 协议层              | Tauri 直接在 Rust 侧运行，不需要额外协议 |
| 引入 Docker Sandbox          | OMP 已提供执行环境                       |
| 引入 Temporal/DBOS           | 桌面应用不需要分布式编排                 |
| 引入完整 assistant-ui 组件库 | Minds 有自己的设计系统                   |
| Computer Use / 浏览器自动化  | 基础设施（Trace/后台任务）未就绪前不做   |

---

## 5. 关键架构决策建议

| 决策           | 建议                                            | 理由                                |
| -------------- | ----------------------------------------------- | ----------------------------------- |
| Trace 存储     | SQLite                                          | 零配置、单文件、桌面完美适配        |
| Trace 数据模型 | 混合 OTel/Langfuse                              | OTel 命名互操作 + Langfuse 类型分类 |
| Span 类型      | 10 种（含 Minds 特有的 Approval）               | 覆盖三个参考项目 + Minds 人机交互   |
| 虚拟化方案     | `@tanstack/react-virtual`，行级                 | assistant-ui 验证过的模式           |
| 消息模型演进   | 渐进式：现有 reducer 不动，UI 层增加 Parts 视图 | 不破坏已有功能                      |
| 执行状态       | Rust enum，编译期保证                           | OpenHands 的 11 态设计              |
| MCP 安全       | 白名单 + 环境变量黑名单                         | Goose 的安全模式                    |
