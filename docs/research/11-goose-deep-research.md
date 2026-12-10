# 11. Goose (oi-kit) 深度研究报告

> 调研时间：2026-12-10
> 来源：https://github.com/block/goose (aaif-goose/goose)
> 状态：已核实源码

## 1. 项目概览

Goose 是 Block (Square) 旗下的开源 AI Agent 项目，现归属 Linux Foundation 下的 Agentic AI Foundation (AAIF)。项目已演化为两层架构：

- **oi-kit (Open Intelligence Kit)**：可复用的 Rust Agent 构建组件库（alpha 阶段），提供状态机、Operation 组合、Provider 抽象、MCP 集成、上下文管理等。
- **goose**：基于 oi-kit 构建的完整 Agent 产品，包含 CLI、Desktop App、ACP 服务端。

版本：v1.63.0，Rust edition 2021，MSRV 1.95.0。Apache-2.0 许可。

## 2. 产品架构

### 2.1 技术栈

| 层              | 技术                                                                                 |
| --------------- | ------------------------------------------------------------------------------------ |
| Agent Runtime   | Rust（oi-kit-agent 状态机 + Operation 组合）                                         |
| MCP 协议        | `rmcp` v3.9.0（Rust MCP SDK，支持 stdio / streamable HTTP / UDS）                    |
| Model Providers | oi-kit-providers（85+ provider，含本地 llama.cpp 推理）                              |
| Desktop App     | **Electron 45** + React 19 + TypeScript 6 + Vite 8 + Tailwind 4                      |
| UI 组件         | Radix UI + shadcn/ui 风格（CVA + tailwind-merge）                                    |
| 前后端通信      | **ACP (Agent Client Protocol)** — goose binary 作为子进程，Desktop 通过 ACP 与之通信 |
| 包管理          | Rust workspace (Cargo) + pnpm workspace (UI)                                         |
| i18n            | react-intl + formatjs                                                                |
| 测试            | vitest (单元/集成) + Playwright (E2E)                                                |

### 2.2 顶层目录结构

```
crates/
  oi-kit-agent/         # 核心：状态机、Operation trait、工具执行、审批、子Agent
  oi-kit-providers/     # Model provider 实现（Anthropic, OpenAI, Gemini, Bedrock...）
  oi-kit-provider-types/ # Provider trait 定义、Conversation/Message 类型
  oi-kit-context-management/ # 上下文窗口管理、compaction
  oi-kit-local-inference/    # llama.cpp 本地推理
  oi-kit-download-manager/   # 模型下载管理
  oi-kit-bindings/           # Python/Kotlin 绑定
  goose-cli/            # CLI 入口
  goose-mcp/            # 内置 MCP 服务器（developer tools, memory, tutorial）
  goose-acp-types/      # ACP 协议类型
  goose-acp-macros/     # ACP 宏
  goose/                # goose 完整 agent 组装（把 oi-kit 组件拼成产品）
  goose-roaming/        # 跨设备同步（iroh 协议）
  goose-test/           # 集成测试
ui/
  desktop/              # Electron 桌面应用
  goose-acp-client/     # ACP 客户端 SDK (TS)
  goose-acp/            # ACP 协议封装
  goose-binary/         # 管理 goose 二进制下载
  text/                 # 文本处理
buzz/                   # 社区自动化（GitHub issue → Nostr 频道）
```

### 2.3 Desktop App 架构关键决策

**Goose Desktop 不使用 Tauri，而是用 Electron + 子进程 ACP 协议。**

```
┌─────────────────────────┐     ACP (stdin/stdout)     ┌──────────────────┐
│  Electron Desktop App   │ ◄────────────────────────► │  goose binary     │
│  (React + Radix UI)     │     JSON-RPC over stdio    │  (Rust, oi-kit)   │
│  纯前端，无 agent 逻辑   │                            │  完整 agent runtime│
└─────────────────────────┘                            └──────────────────┘
```

Desktop 本身是一个**薄客户端**：

- 启动 goose binary 作为子进程
- 通过 `@agentclientprotocol/sdk` 与之通信
- 所有 agent 逻辑（推理、工具执行、MCP、审批）都在 Rust 进程中
- UI 只负责渲染、用户交互、发送 prompt、接收流式事件

**对 Minds 的启示**：Minds 用 Tauri（Rust 原生）而非 Electron，且 OMP runtime 直接在 Rust 侧运行。这意味着 Minds 不需要 ACP 这层间接——可以直接在 Rust 侧调用 runtime，延迟更低、内存更省。但 Goose 的"薄客户端"思路值得借鉴：UI 层尽量不持有 agent 状态。

## 3. 核心架构：oi-kit 状态机 + Operation 组合

### 3.1 状态机 (StateMachine)

`oi-kit-agent/src/machine.rs`

状态机是 Goose agent 的核心。它由一组有序的 `Step` 组成，每个 Step 是一个 `Operation` 或 `Inference`：

```rust
pub struct StateMachine<'a, S, E = ConversationEffect> {
    steps: Vec<Step<'a, S, E>>,
    cancel: CancellationToken,
    interrupted_step: Mutex<Option<usize>>,
}
```

运行循环：

1. `run()` 加载 session → 调用 `step()` → 得到 `StepResult`（包含 effects）
2. 通过 `EffectHandler::apply_effects()` 持久化 effects
3. 根据 `RunStatus` 决定继续、yield（等待外部输入）、或取消
4. 取消时有完整的 `finalize()` 流程：向未完成的 tool call 写入 "interrupted" 响应

关键类型参数：

- `S: MachineSession` — 会话（包含 Conversation）
- `E: MachineEffect` — 效果类型（默认 `ConversationEffect`：AppendMessage / ReplaceConversation / PatchToolRequestMeta 等）

### 3.2 Operation Trait

`oi-kit-agent/src/operation.rs`

```rust
pub trait Operation<S, E> {
    fn name(&self) -> &'static str;
    async fn run(&self, session: &S, conversation: &Conversation, emit: &Emitter) 
        -> Result<OperationResult<E>>;
    async fn inference_tools(&self, session: &S) -> Result<Vec<Tool>>;        // 向 LLM 注册的工具
    async fn prompt_parts(&self, session: &S, conversation: &Conversation) 
        -> Result<Vec<(String, String)>>;  // 系统提示词片段
    async fn moim_parts(&self, session: &S, conversation: &Conversation) 
        -> Result<Vec<String>>;           // turn-context 提示词
    async fn amend_tool_results(&self, ...) -> Result<()>;                    // 修改工具结果
    async fn commands(&self, session: &S) -> Result<Vec<Command>>;            // 斜杠命令
    async fn finalize_cancellation(&self, ...) -> Vec<E>;                     // 取消清理
}
```

返回值：

- `NotApplicable` — 跳过此 Operation
- `Applied(StepResult)` — 产生了效果，包含 `RunStatus`:
  - `Continuing` — 继续循环
  - `Yielded` — 等待外部输入（如用户审批）
  - `Cancelled` — 用户取消

### 3.3 内置 Operations

| Operation                | 文件                      | 职责                                       |
| ------------------------ | ------------------------- | ------------------------------------------ |
| `ToolOperation`          | `tool.rs`                 | 广告工具给 LLM、执行 pending 的 tool calls |
| `ToolApprovalOperation`  | `tool_approval.rs`        | 工具审批拦截（Allow/Deny/Ask）             |
| `SubagentOperation`      | `subagent.rs`             | 子 Agent 启动、监控、结果收集              |
| `Inference` (trait)      | `inference.rs`            | 调用 LLM provider                          |
| `MaxTurnsOperation`      | `max_turns.rs`            | 限制最大轮次                               |
| `EmptyResponseOperation` | `empty_response.rs`       | 处理 LLM 空响应                            |
| `ExitOnError`            | `exit_on_error.rs`        | 错误时退出                                 |
| `FinalOutput`            | `final_output.rs`         | 提取最终输出                               |
| `SteerOperation`         | `steer.rs`                | 用户引导/干预                              |
| `SlashCommand`           | `slash_command.rs`        | 斜杠命令处理                               |
| `Compaction`             | `compaction/`             | 上下文压缩                                 |
| `ToolVisibility`         | `tool_visibility.rs`      | 控制工具可见性                             |
| `UnhandledToolCalls`     | `unhandled_tool_calls.rs` | 处理未匹配的工具调用                       |

**优先级：P0** — 这套 Operation 组合模式是 Goose 最核心的设计。Minds 目前的 Runtime Adapter 是 trait-based 的，但缺少这种可组合的 Operation 管道。建议参考。

## 4. Extension / MCP 系统

### 4.1 Extension 配置模型

`oi-kit-agent/src/extension.rs`

Goose 的 "Extension" 就是 MCP Server 的封装。配置模型：

```rust
pub enum ExtensionConfig {
    Stdio {
        name: String,
        cmd: String,
        args: Vec<String>,
        envs: Envs,
        env_keys: Vec<String>,     // 从 secret store 解析
        timeout: Option<u64>,
        cwd: Option<String>,
        available_tools: Vec<String>,  // 工具白名单
        // ...
    },
    StreamableHttp {
        name: String,
        uri: String,
        headers: HashMap<String, String>,
        socket: Option<String>,    // Unix Domain Socket
        client_id: Option<String>, // OAuth
        client_secret_key: Option<String>,
        scopes: Vec<String>,
        // ...
    },
}
```

关键设计点：

- **环境变量安全**：`Envs` 有 31 个黑名单变量（PATH, LD_PRELOAD, PYTHONPATH 等），防止通过 env 劫持
- **Secret 解析**：`env_keys` 从 secret store（如 keyring）解析，不直接写在配置里
- **变量替换**：`${VAR}` 和 `$VAR` 语法，支持在 cmd/uri/headers 中引用
- **工具白名单**：`available_tools` 可限制从某个 MCP server 暴露哪些工具

### 4.2 内置 MCP 服务器 (goose-mcp)

`crates/goose-mcp/` 提供多个 bundled MCP server：

- `computer-controller` — 屏幕控制（截屏、点击、输入）
- `document-tools` — PDF/DOCX/Spreadsheet 操作
- `memory-server` — 持久化记忆
- `tutorial-server` — 教程引导
- `autovisualiser` — 自动可视化

Feature flags 控制编译：`bundled-mcp = ["autovisualiser", "computer-controller", "document-tools", "memory-server", "tutorial-server"]`

### 4.3 Extension Registry

`oi-kit-agent/src/extension/registry.rs` — 管理已注册 extension 的生命周期。

**对 Minds 的启示**：

- Goose 的 extension 配置格式与 Minds 的 mcp.json 类似，但多了 `available_tools` 白名单和 `env_keys` secret 解析。
- 环境变量黑名单是好主意，Minds 可以考虑。
- Goose 用 `rmcp` 作为 MCP SDK，Minds 也应该用同一个库（已在 Cargo.toml 中）。

**优先级：P1** — MCP 管理差异不大，但 `available_tools` 白名单和 env 安全值得吸收。

## 5. 工具执行模型

### 5.1 ToolProvider trait

```rust
pub trait ToolProvider<S> {
    async fn tools(&self, session: &S) -> Result<Vec<Tool>>;
    async fn call(&self, session: &S, request_id: &str, call: CallToolRequestParams, 
                  emit: &Emitter) -> Result<CallToolResult, ErrorData>;
}
```

`ToolOperation` 聚合多个 `ToolProvider`：

- 内置工具通过 `with_sync_tool::<T>()` / `with_async_tool::<T>()` 注册
- 外部工具通过 `with_provider(Arc<dyn ToolProvider>)` 注册（MCP server 就是一个 ToolProvider）
- 工具名必须全局唯一，重复注册会报错

### 5.2 执行流程

1. LLM 返回 tool_call → 写入 Conversation 作为 `ToolRequest`
2. 状态机下一轮 → `ToolApprovalOperation` 先检查是否需要审批
3. 审批通过 → `ToolOperation::run()` 找到 pending tool requests → 调用对应 provider
4. 结果写入 `Message::tool_response` → 作为 effect 持久化
5. 状态机继续 → 回到 Inference 把结果发给 LLM

**优先级：P1** — Minds 已有工具执行，但 Goose 的 ToolProvider 抽象和"审批作为独立 Operation"的解耦方式更干净。

## 6. 工具审批系统

### 6.1 ToolApproval trait

```rust
pub trait ToolApproval<S> {
    async fn check(&self, session: &S, conversation: &Conversation, 
                   requests: &[&ToolRequest]) -> Result<Vec<ApprovalDecision>>;
    async fn on_confirmation(&self, session: &S, request: &ToolRequest, 
                             permission: &Permission) -> Result<()>;
}

pub enum ApprovalDecision {
    Allow,
    Deny { reason: String },
    Ask { prompt: Option<String> },
}
```

### 6.2 审批流程

1. `ToolApprovalOperation` 扫描 conversation 中自 kickoff 以来的消息
2. 维护 `seen` 集合（已审批的 tool call IDs，记录在 message metadata 中）
3. 对未审批的 tool calls 调用 `ToolApproval::check()`
4. 如果决策是 `Ask`，生成 `ActionRequired::ToolConfirmation` 消息 → yield 状态机
5. 用户响应后（`Permission::AllowOnce` / `AlwaysAllow` / deny），状态机恢复

关键：审批是**声明式的**——它通过 `yielded()` 暂停状态机，而不是阻塞线程。UI 通过 ACP 事件得知需要审批，用户响应后通过 ACP 命令恢复。

**对 Minds 的启示**：Minds 已有 path rules + hooks 的审批系统。Goose 的"审批是状态机中的一个 Operation"模式更优雅——它让审批成为可组合、可替换的管道组件，而不是硬编码在工具执行中。

**优先级：P1** — 考虑将 Minds 的审批重构为 Operation。

## 7. 子 Agent 系统

### 7.1 SubagentRunner trait

```rust
pub trait SubagentRunner<S> {
    fn requested_subagent_session_ids(&self, parent: &S, message: &Message) -> Vec<String>;
    async fn start(&self, parent: &S, subagent_session_id: &str, 
                   cancel: CancellationToken) -> OperationStream<'static, SubagentUpdate>;
    fn on_subagent_finished(&self, subagent_session_id: &str, outcome: &SubagentOutcome, 
                            remaining: usize, emit: &Emitter);
}

pub enum SubagentOutcome {
    Completed(String),
    Failed(String),
    Cancelled,
}

pub enum SubagentUpdate {
    ToParent(Message),      // 子 agent 的消息转发给父 conversation
    Finished(SubagentOutcome),
}
```

### 7.2 子 Agent 执行

- `SubagentOperation` 扫描 conversation 找出 pending 的子 agent
- 通过 `SubagentRunner::start()` 启动，返回一个 `Stream<SubagentUpdate>`
- 支持并发控制：`with_max_concurrency(NonZeroUsize)`
- 子 agent 的消息通过 `ToParent` 变体实时转发
- 完成结果注入父 conversation 作为隐藏消息（`with_visibility(false, true)` — agent 可见但用户不可见）
- 取消时有完整的 `finalize_cancellation()` 处理

**对 Minds 的启示**：Minds 目前没有子 agent 系统。Goose 的实现展示了如何将子 agent 建模为 Operation——它不破坏状态机的单线程循环，而是通过 Stream 异步产出更新。

**优先级：P2** — 子 agent 是高级功能，Minds 可以先做好单 agent 再扩展。

## 8. Provider / Model 管理

### 8.1 架构

- `oi-kit-provider-types/` — 定义 Provider trait、Conversation/Message 类型
- `oi-kit-providers/` — 实现 85+ provider（Anthropic, OpenAI, Gemini, Bedrock, OpenRouter, Databricks, etc.）
- `oi-kit-local-inference/` — llama.cpp 本地推理（直接加载 GGUF 模型，无需 Ollama）

### 8.2 关键能力

- **Declarative providers**：通过配置文件定义新 provider（无需写代码）
- **Local inference**：通过 llama-cpp-2 直接运行本地模型
- **Model download**：`oi-kit-download-manager` 管理模型下载和缓存
- **Context management**：`oi-kit-context-management` 处理上下文窗口管理和 compaction

**优先级：P2** — Minds 通过 OMP 间接获得 provider 支持。如果未来 Minds 需要直连 provider，oi-kit-providers 是成熟的参考。

## 9. 会话 / 对话模型

### 9.1 Conversation 类型

```rust
// oi-kit-provider-types
pub struct Conversation {
    messages: Vec<Message>,
    // ...
}

pub struct Message {
    pub id: Option<String>,
    pub role: Role,
    pub content: Vec<MessageContent>,
    pub metadata: MessageMetadata,
    // visibility controls
}
```

### 9.2 持久化与恢复

- Session 通过 `SessionLoader::load(session_id)` 加载
- 状态机每次 step 后通过 `EffectHandler::apply_effects()` 持久化
- 恢复时状态机从持久化的 conversation 重建，通过 message metadata 中的 `operation_note` 恢复状态
- 支持从保存的状态恢复执行（"resume from saved state"）

### 9.3 上下文管理

- `oi-kit-context-management` 负责上下文窗口管理
- Compaction 是一个独立的 Operation，在上下文接近限制时触发
- Provider 报告的 `reported_context_tokens` 用于精确跟踪

**优先级：P1** — Minds 的 session 管理可以参考 Goose 的 "metadata 记录操作状态" 模式，实现可靠的恢复。

## 10. 事件系统

```rust
pub enum AgentEvent {
    Message(Message),
    Usage(ProviderUsage),
    MessageUsage { message_id: Option<String>, usage: MessageUsage },
    McpNotification((String, ServerNotification)),
    HistoryReplaced(Conversation),
}
```

通过 `Emitter`（`mpsc::UnboundedSender<AgentEvent>`）发送事件。UI 层订阅这些事件来更新界面。

**对 Minds 的启示**：Minds 目前缺少结构化的执行追踪。Goose 的 `AgentEvent` 枚举是一个好的起点——它区分了消息、用量、MCP 通知和历史替换。

**优先级：P0** — 结构化事件是 Minds 缺失的关键能力。

## 11. ACP (Agent Client Protocol)

Goose Desktop 通过 ACP 与 goose binary 通信。ACP 是一个基于 JSON-RPC 的协议：

- 客户端（Desktop）发送 prompt、审批响应、取消命令
- 服务端（goose binary）流式返回消息、工具活动、审批请求
- 支持通过 `goose acp` 命令启动

**对 Minds 的启示**：Minds 不需要 ACP（Tauri 直接在 Rust 侧运行 agent），但 ACP 的**消息格式**值得参考——它定义了前端需要哪些事件类型。

## 12. 关键设计决策总结

| 决策         | Goose 的做法                 | Minds 的做法          | 差异分析                      |
| ------------ | ---------------------------- | --------------------- | ----------------------------- |
| Desktop 框架 | Electron + 子进程 ACP        | Tauri 2 (Rust 原生)   | Minds 更轻量，无需 IPC 间接层 |
| Agent 架构   | 状态机 + Operation 组合      | Runtime Adapter trait | Goose 更灵活可组合            |
| MCP SDK      | rmcp (Rust)                  | 通过 OMP CLI 间接     | Minds 应直接用 rmcp           |
| 工具审批     | 独立 Operation，yield 状态机 | Path rules + hooks    | Goose 更解耦                  |
| 子 Agent     | Operation + Stream           | 无                    | Goose 有完整实现              |
| 配置格式     | YAML/JSON extension config   | mcp.json              | 类似，Goose 多了白名单        |
| Provider     | 直连 85+ provider            | 通过 OMP 间接         | 架构差异大                    |
| 上下文管理   | 独立 crate + compaction      | 无                    | Minds 需要此能力              |
| 事件系统     | AgentEvent 枚举              | 无结构化追踪          | Minds 急需                    |

## 13. 对 Minds 的建议（按优先级）

### P0 — 立即需要

1. **结构化事件系统**：参考 `AgentEvent` 设计 Minds 的执行追踪事件枚举。这是 Minds 目前完全缺失的。
2. **Operation 组合模式**：Minds 的 Runtime Adapter 应该演进为可组合的 Operation 管道，而不是单一 trait。

### P1 — 近期吸收

3. **工具审批解耦**：将 Minds 的审批系统重构为独立的"审批 Operation"，与工具执行分离。
4. **MCP 管理增强**：添加 `available_tools` 白名单、环境变量黑名单、secret store 集成。
5. **Session 恢复**：参考 Goose 的 metadata-based 状态恢复模式。

### P2 — 中期规划

6. **子 Agent 系统**：参考 `SubagentOperation` 设计，但需要等 Minds 的单 agent 稳定后再做。
7. **上下文管理**：当 Minds 直连 provider 时需要 compaction 能力。
8. **Provider 直连**：评估是否需要绕过 OMP 直连 provider。

### P3 — 长期考虑

9. **本地推理**：llama.cpp 集成（oi-kit-local-inference）。
10. **跨设备同步**：goose-roaming 基于 iroh 协议的方案。

## 14. 不适用于 Minds 的部分

| Goose 特性         | 不适用原因                          |
| ------------------ | ----------------------------------- |
| Electron 桌面框架  | Minds 用 Tauri 2，更轻量            |
| ACP 协议层         | Tauri 直接在 Rust 侧运行，无需 IPC  |
| OMP 间接调用       | Goose 直连 provider，Minds 通过 OMP |
| Python/Kotlin 绑定 | Minds 是纯 Rust + TypeScript        |
| Buzz 社区自动化    | 与 agent 核心无关                   |
| Custom Distros     | Minds 不需要品牌定制分发            |
| WASM 支持          | Minds 是桌面应用，不需要 WASM       |

## 15. 值得直接参考的代码文件

| 文件                                       | 参考价值                          |
| ------------------------------------------ | --------------------------------- |
| `crates/oi-kit-agent/src/machine.rs`       | 状态机核心循环设计                |
| `crates/oi-kit-agent/src/operation.rs`     | Operation trait + Effect 类型系统 |
| `crates/oi-kit-agent/src/tool_approval.rs` | 声明式审批 Operation              |
| `crates/oi-kit-agent/src/tool.rs`          | ToolProvider 抽象 + 工具执行      |
| `crates/oi-kit-agent/src/subagent.rs`      | 子 Agent 作为 Operation           |
| `crates/oi-kit-agent/src/extension.rs`     | Extension 配置模型 + 安全         |
| `crates/oi-kit-agent/src/events.rs`        | AgentEvent 枚举设计               |
| `crates/oi-kit-agent/src/compaction/`      | 上下文压缩策略                    |
