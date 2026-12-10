# 12. OpenHands 深度研究报告

> 调研时间：2026-12-10
> 来源：https://github.com/All-Hands-AI/OpenHands · https://docs.openhands.dev
> 状态：已核实官方文档 + 前端源码；SDK 源码仓库（software-agent-sdk）通过文档间接核实

## 1. 项目概览

OpenHands 是一个开源 AI Agent 平台，由 All Hands AI 维护。项目经历了重大架构重构——从单体 Python 应用演化为**多仓库 + 多包**架构。当前品牌名为 **Agent Canvas**（前端）+ **software-agent-sdk**（后端 SDK）。

### 1.1 仓库结构

| 仓库                                      | 职责                 | 技术栈                                     |
| ----------------------------------------- | -------------------- | ------------------------------------------ |
| **OpenHands/OpenHands** (Agent Canvas)    | 前端 Web 应用        | TypeScript, React, Zustand, TanStack Query |
| **OpenHands/software-agent-sdk**          | 后端 SDK（4 个子包） | Python, Pydantic, FastAPI, WebSocket       |
| **OpenHands/openhands-typescript-client** | TypeScript 客户端库  | TypeScript                                 |
| **OpenHands/automation**                  | 定时/事件触发自动化  | 独立服务                                   |

### 1.2 SDK 四包架构

software-agent-sdk 内含四个 Python 包：

| 包                       | 职责                                             |
| ------------------------ | ------------------------------------------------ |
| `openhands.sdk`          | 核心：Agent、Conversation、Event、LLM、Tool 抽象 |
| `openhands.tools`        | 预置工具（Terminal、FileEditor 等）              |
| `openhands.workspace`    | 执行环境抽象（Local / Docker / Remote）          |
| `openhands.agent_server` | 服务端：FastAPI + WebSocket，OpenAI 兼容 API     |

两种部署模式：

- **Local**：SDK + tools，单进程，直接在本机执行
- **Production**：全部 4 包，Docker 沙箱隔离，Agent Server 提供远程 API

**关键设计**：同一份 Agent 代码在两种模式下无需修改，只需切换 workspace 类型。

## 2. 事件系统（Event System）

这是 OpenHands 最核心的设计，也是 Minds 最大的缺口。

### 2.1 事件类型层次

```
Event (Pydantic BaseModel, 不可变)
├── LLMConvertibleEvent (可转为 LLM 消息的事件)
│   ├── MessageEvent (用户/Agent 消息)
│   │   └── role: "user" | "assistant"
│   ├── ActionEvent (工具调用)
│   │   ├── tool_name: str
│   │   ├── tool_args: dict
│   │   ├── source: "agent" | "user" | "environment"
│   │   └── llm_message_status: 控制是否进入 LLM 上下文
│   ├── SystemPromptEvent (系统提示词)
│   ├── CondensationSummaryEvent (压缩摘要)
│   └── ObservationBaseEvent (工具执行结果)
│       ├── ObservationEvent (正常结果)
│       ├── UserRejectObservation (用户拒绝)
│       └── AgentErrorEvent (工具级错误，LLM 可见)
│
└── Internal Event (不进入 LLM 上下文)
    ├── ConversationStateUpdateEvent (状态变更通知)
    ├── CondensationRequest / Condensation (压缩请求/完成)
    └── PauseEvent (暂停信号)
```

### 2.2 事件的关键设计决策

**Source 与 Role 分离**：事件的 `source`（user/agent/environment）独立于 LLM 的 `role`。这允许 environment 产生的事件（如文件变更通知）与 user/agent 消息区分开，但在转为 LLM 消息时可以灵活映射。

**LLM 可见 vs 内部**：只有 `LLMConvertibleEvent` 子类能转为 LLM 消息。`ConversationStateUpdateEvent`、`PauseEvent` 等内部事件永远不进入 LLM 上下文。这避免了状态管理噪音污染对话历史。

**AgentErrorEvent vs ConversationErrorEvent**：前者是工具级错误（LLM 可以据此调整策略），后者是系统级错误（不暴露给 LLM）。这个区分很重要——Minds 目前没有这种分层。

**不可变 + 追加写入**：事件一旦创建不可修改，只能追加到 EventLog。这保证了完整的审计轨迹，也使得并发安全变得简单（FIFO 锁保护追加）。

### 2.3 EventLog

EventLog 是事件的追加式存储，提供高效查询：

- 按类型过滤（如"所有 ActionEvent"）
- 按 source 过滤
- 按 LLM 可见性过滤
- 支持序列化/反序列化（每个事件一个 JSON 文件）

## 3. 会话（Conversation）架构

### 3.1 工厂模式

```python
Conversation(agent, workspace, ...)
  ├── workspace 是本地 → LocalConversation（同进程执行）
  └── workspace 是远程 → RemoteConversation（通过 Agent Server API）
```

工厂根据 workspace 类型自动选择实现，调用方代码无需修改。

### 3.2 ConversationState

Pydantic 模型，包含：

- **EventLog**：完整事件历史
- **execution_status**：当前执行状态
- **agent_config**：Agent 配置（LLM、tools、MCP）
- **statistics**：token 用量、成本等
- **secrets**：管理的凭证
- **agent_state**：自定义运行时状态

任何公开字段的修改都通过 `__setattr__` 自动触发持久化。

### 3.3 执行状态机

```
AgentState 枚举：
  LOADING → INIT → RUNNING ↔ AWAITING_USER_INPUT
                         ↘ PAUSED → RUNNING (resume)
                         ↘ STOPPED
                         ↘ FINISHED
                         ↘ ERROR
                         ↘ RATE_LIMITED
                         ↘ AWAITING_USER_CONFIRMATION → USER_CONFIRMED / USER_REJECTED
```

前端额外维护 `ExecutionStatus`（更粗粒度），按 conversation ID 隔离，防止规划对话的状态覆盖主对话。

### 3.4 暂停与恢复

- `conversation.pause()`：从另一线程发送暂停信号
- 暂停后 Agent 停止当前 step，状态变为 PAUSED
- `conversation.run()`：恢复执行
- 暂停期间可以 `send_message()` 插入新指令

这个机制对 Minds 的长任务管理非常有价值。

### 3.5 持久化

目录结构：

```
conversations/
  <conversation-id>/
    base_state.json      # Agent 配置、执行状态、统计
    events/
      event-00000-<id>.json  # 每个事件一个文件
      event-00001-<id>.json
      ...
```

设计要点：

- 事件增量追加（一事件一文件），不需要重写整个历史
- base_state 每次变更覆盖写入（原子性）
- 恢复时事件可惰性加载
- 支持跨进程/跨会话恢复

## 4. Workspace（执行环境）

### 4.1 抽象层次

```
BaseWorkspace (抽象基类)
├── LocalWorkspace → 直接 subprocess 执行
├── DockerWorkspace → 自动创建容器，HTTP API 代理
└── RemoteAPIWorkspace → 连接已有 Agent Server
```

核心操作：

- `execute_command()` → `CommandResult(stdout, stderr, exit_code, timeout, duration)`
- `file_upload()` / `file_download()` → `FileOperationResult`
- Context manager（`__enter__` / `__exit__`）管理生命周期

### 4.2 对 Minds 的适用性

OpenHands 的 Workspace 抽象主要解决"同一 Agent 在本地开发和生产沙箱间切换"的问题。Minds 的场景不同——OMP 已经提供了执行环境，Minds 不需要自建 Docker 沙箱。但 `CommandResult` 的结构化设计和 Context manager 的生命周期管理值得借鉴。

## 5. 前端架构（Agent Canvas）

### 5.1 技术栈

| 层       | 技术                             |
| -------- | -------------------------------- |
| 框架     | React + TypeScript               |
| 状态管理 | Zustand（29 个 store）           |
| 数据获取 | TanStack Query + Service 层抽象  |
| 实时通信 | WebSocket（Agent Server → 前端） |
| REST API | 会话 CRUD                        |
| 构建     | Vite                             |

### 5.2 Store 结构

关键 store：

- `conversation-store`：会话 UI 状态（标签页、模式、面板可见性、待发消息）
- `conversation-state-store`：按 conversation ID 隔离的 ExecutionStatus
- `event-message-store`：已提交事件 ID 追踪
- `agent-store`：Agent 配置状态
- `session-activity-store`：会话活动追踪
- `metrics-store`：token 用量和成本
- `browser-store`：浏览器面板状态
- `goal-store`：目标/任务追踪

### 5.3 API 服务层

76 个 API 文件，按功能域组织：

- `conversation-service/`：会话 CRUD + 消息发送
- `event-service/`：事件查询
- `runtime-service/`：运行时管理
- `automation-service/`：自动化配置
- `config-service/` / `settings-service/`：配置管理
- `backend-registry/`：后端注册

每个服务遵循 `feature-service.api.ts` + `feature.types.ts` 模式，使用 `@openhands/typescript-client` 与 Agent Server 通信。

### 5.4 前端边界

Agent Canvas 明确**不负责**：

- 执行 Agent（交给 Agent Server）
- 管理沙箱（交给 Workspace）
- 存储凭证（交给后端）

前端只做：渲染、状态管理、UI 动作 → API 调用。

## 6. 可观测性（Observability）

### 6.1 架构

基于 OpenTelemetry (OTEL)，支持任意 OTLP 兼容后端（Laminar、MLflow、Honeycomb、Jaeger 等）。

自动追踪：

- `agent.step`：Agent 每步执行
- `tool.execute`：工具调用（含输入/输出）
- `llm.completion`：LLM API 调用
- `conversation` 生命周期事件
- 浏览器自动化会话

### 6.2 Trace 层次

```
conversation (root span, session_id = conversation UUID)
  └── conversation.run
      ├── agent.step
      │   ├── llm.completion
      │   └── tool.execute
      ├── agent.step
      │   ├── llm.completion
      │   └── tool.execute
      └── ...
```

每个 conversation 对应一个 session ID（UUID），所有 span 按 conversation 分组。

### 6.3 自动属性

每个 span 自动附加：

- `conversation_id`：会话 UUID
- `tool_name`：工具名称
- `action.kind`：动作类型
- `session_id`：会话分组标识

### 6.4 配置方式

零代码启用——设置环境变量即自动开启追踪：

- `LMNR_PROJECT_API_KEY`：Laminar（AI 专用可观测平台）
- `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT`：通用 OTLP 后端

无环境变量时自动跳过，零开销。

## 7. 自动化（Automation）

独立服务，支持：

- **定时触发**：cron 表达式调度 Agent 执行
- **事件触发**：特定事件（如 GitHub webhook）触发 Agent
- 每个自动化任务关联一个 Agent 配置和工作区

## 8. 对 Minds 的适用性评估

### 8.1 高优先级可吸收（P0-P1）

| 机制                                  | 来源                                 | Minds 落点                                   | 优先级 |
| ------------------------------------- | ------------------------------------ | -------------------------------------------- | ------ |
| **事件类型层次**                      | SDK Event 系统                       | `packages/core/events/` 或 `crates/runtime/` | **P0** |
| **LLM 可见 vs 内部事件分离**          | LLMConvertibleEvent 设计             | 事件入 LLM 上下文前的过滤层                  | **P0** |
| **Source 与 Role 分离**               | Event.source vs LLM role             | 适配器层映射                                 | **P0** |
| **追加式 EventLog**                   | ConversationState + EventLog         | 会话持久化与审计                             | **P1** |
| **执行状态机**                        | AgentState 枚举                      | `crates/runtime/` 状态管理                   | **P0** |
| **暂停/恢复机制**                     | conversation.pause() / run()         | 长任务管理                                   | **P1** |
| **按 conversation ID 隔离的前端状态** | conversation-state-store             | Zustand store 设计                           | **P1** |
| **OTEL 自动追踪**                     | Observability 系统                   | `crates/tracing/`                            | **P1** |
| **Trace 层次结构**                    | conversation → run → step → tool/llm | 工具调用记录与回放                           | **P1** |

### 8.2 中优先级可吸收（P2）

| 机制                                          | 来源                        | Minds 落点                             | 优先级 |
| --------------------------------------------- | --------------------------- | -------------------------------------- | ------ |
| **持久化目录结构**                            | base_state.json + events/   | 会话存储方案                           | **P2** |
| **自动持久化（`__setattr__` 触发）**          | ConversationState           | Rust 侧可用 property setter 或 watcher | **P2** |
| **Condenser（上下文压缩）**                   | CondensationRequest/Summary | 与 OMP compaction 协同                 | **P2** |
| **AgentErrorEvent vs ConversationErrorEvent** | 错误分层                    | 错误处理策略                           | **P2** |
| **Service 层抽象**                            | api/ 目录结构               | bridge/ 或 packages/ 的 API 组织       | **P2** |

### 8.3 不适合直接移植

| 机制                        | 原因                                             |
| --------------------------- | ------------------------------------------------ |
| **Docker Workspace**        | Minds 通过 OMP 官方二进制运行，不需要自建沙箱    |
| **Agent Server（FastAPI）** | Minds 是桌面应用，Rust 侧直接管理 runtime 进程   |
| **WebSocket 实时推送**      | Minds 用 Tauri IPC（命令 + 事件），不走网络协议  |
| **Python Pydantic 模型**    | Minds 后端是 Rust，需要重新实现类型系统          |
| **TanStack Query**          | Minds 的数据获取模式不同（本地 IPC，非远程 API） |
| **多用户/多租户**           | Minds 是单用户桌面应用                           |

## 9. 重点深入：事件模型设计

### 9.1 Minds 应采用的事件模型

基于 OpenHands 的设计，结合 Minds 的 Tauri + Rust 架构：

```rust
// 核心事件 trait
pub trait Event: Serialize + Deserialize {
    fn id(&self) -> EventId;
    fn timestamp(&self) -> DateTime<Utc>;
    fn source(&self) -> EventSource;  // User | Agent | Environment
    fn conversation_id(&self) -> ConversationId;
}

// LLM 可转换事件
pub trait LLMConvertibleEvent: Event {
    fn to_llm_message(&self) -> LLMMessage;
}

// 具体事件类型
pub enum MindsEvent {
    // LLM 可见
    Message(MessageEvent),
    Action(ActionEvent),
    Observation(ObservationEvent),
    SystemPrompt(SystemPromptEvent),
    
    // 内部
    StateChange(StateChangeEvent),
    PauseRequest(PauseRequestEvent),
    Condensation(CondensationEvent),
}
```

### 9.2 事件流

```
OMP Runtime (RPC frames)
  → Rust adapter (crates/runtime-omp/)
    → 转换为 MindsEvent
      → 追加到 EventLog
      → 通过 Tauri event 推送到前端
        → Zustand store 更新 UI
```

关键：OMP wire 类型只在 adapter 层出现，转换为 Minds 领域事件后进入系统。这与 AGENTS.md 的规则 3（UI 与 packages 对 OMP 零感知）完全一致。

## 10. 重点深入：任务生命周期

### 10.1 OpenHands 的生命周期

```
创建 Conversation
  → send_message() (用户输入)
  → run() (启动 Agent 循环)
    → Agent.step() (推理-行动循环)
      → LLM.completion() (获取下一步动作)
      → Tool.execute() (执行工具)
      → Observation (收集结果)
    → 循环直到完成/出错/等待输入
  → pause() (可选，暂停)
  → send_message() (追加输入)
  → run() (恢复)
  → FINISHED / STOPPED / ERROR
```

### 10.2 Minds 的映射

```
用户创建会话
  → Tauri command: start_session
    → Rust: 启动 OMP 进程 (omp --mode rpc-ui)
      → RPC 帧流 → adapter 转换为 MindsEvent
        → EventLog 追加
        → Tauri event → 前端 store 更新
  → 用户暂停: Tauri command: pause_session
    → Rust: 向 OMP 发送暂停信号
  → 用户恢复: Tauri command: resume_session
  → 会话结束: OMP 进程退出
    → EventLog 持久化
    → 状态归档
```

### 10.3 后台任务

OpenHands 的 Automation 服务提供定时/事件触发的 Agent 执行。Minds 目前不需要完整的自动化服务，但应考虑：

- 允许 Agent 在后台继续执行（用户切换到其他会话）
- 后台任务的资源限制（CPU、内存、token 预算）
- 任务完成通知（系统通知 / 声音 / 角标）

## 11. 与 Goose 研究的对照

| 维度      | Goose (oi-kit)               | OpenHands                  | Minds 选择                                 |
| --------- | ---------------------------- | -------------------------- | ------------------------------------------ |
| 事件模型  | Operation trait + 状态机转换 | Pydantic Event 层次        | 借鉴 OH 的 LLM 可见/内部分层               |
| 状态管理  | Rust 状态机（编译期保证）    | Python 运行时状态          | Rust 实现，借鉴 OH 状态机设计              |
| 持久化    | 无内建（依赖外部）           | 内建 EventLog + base_state | 采用 OH 的追加式 EventLog                  |
| 可观测性  | 无内建                       | OpenTelemetry 全链路       | 采用 OH 的 OTEL 方案                       |
| 暂停/恢复 | 审批等待（状态机内建）       | 显式 pause()/run() API     | 结合两者：内建状态机 + 显式 API            |
| 前端      | Electron 薄客户端            | React + WebSocket          | Tauri + IPC（更接近 Goose 的薄客户端思路） |
| 沙箱      | 无（直接执行）               | Docker 隔离                | OMP 提供，不需要自建                       |

## 12. 总结与建议

### 12.1 核心收获

1. **事件模型是 Agent 系统的基石**。OpenHands 的 LLM 可见/内部事件分离、Source/Role 分离、追加式 EventLog 是成熟设计，Minds 应在 Phase 1 就建立这个基础。

2. **执行状态机需要显式建模**。OpenHands 的 11 态 AgentState 枚举覆盖了所有边界情况（包括 rate_limited、awaiting_confirmation），Minds 应定义自己的状态枚举并在 Rust 侧用类型系统保证合法性。

3. **可观测性应是零配置启用**。OpenHands 的环境变量自动检测 + OTEL 标准协议是最佳实践，Minds 应在 Rust 侧用 `tracing` crate 实现，后端可对接 OTLP。

4. **持久化要支持增量追加**。OpenHands 的"一事件一文件 + base_state 覆盖"模式简单有效，Minds 可用 SQLite 替代但保持追加语义。

### 12.2 优先级路线图

| 阶段    | 吸收内容                                      |
| ------- | --------------------------------------------- |
| Phase 1 | 事件类型定义、执行状态机、EventLog 基础       |
| Phase 2 | 暂停/恢复、按会话隔离的前端状态、OTEL tracing |
| Phase 3 | 持久化（EventLog 存储方案）、Condenser 集成   |
| Phase 4 | 自动化（后台任务调度）                        |

### 12.3 不吸收

- Docker Workspace（OMP 已覆盖）
- Agent Server / WebSocket（Tauri IPC 替代）
- Python 代码（Rust 重新实现）
- 多用户/多租户支持
