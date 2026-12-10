# 16 - 架构演进方案

> 状态：草案  
> 创建：2026-12-23  
> 依赖：[runtime-adapter.md](../architecture/runtime-adapter.md)、[13-agent-trace-research.md](./13-agent-trace-research.md)、[07-mechanisms-to-adopt.md](./07-mechanisms-to-adopt.md)

本文档描述 Minds 从当前单会话架构向多会话、可观测、可扩展架构演进的全景蓝图。分为两部分：第一部分用架构图展示当前状态与目标状态的差异；第二部分深入 RuntimeAdapter trait 的演进方案，给出可直接实施的 Rust 类型定义与迁移路径。

---

## 1. 当前架构与目标架构

### 1.1 当前架构

```mermaid
graph TB
    subgraph Renderer["React 渲染层 (apps/desktop/src)"]
        direction LR
        F1[conversation]
        F2[settings]
        F3[workspace]
        F4[shell]
        F5[palette]
        F6[sessions]
        F7[setup]
        F8[engine]
        F9[glass]
        F10[onboarding]
    end

    subgraph Bridge["Bridge 层 (26 模块)"]
        direction LR
        B1[runtime.ts]
        B2[runtime-port.ts]
        B3[runtime-query.ts]
        B4[session-events.ts]
        B5[sessions.ts]
        B6[settings.ts]
        B7[approval.ts]
        B8[agents.ts]
        B9[mcp.ts]
        B10[skills.ts]
        B11[hooks.ts]
        B12[git.ts]
        B13[workspace.ts]
        B14[terminal.ts]
        B15[engine.ts]
        B16[glass.ts]
        B17[window.ts]
        B18[checks.ts]
        B19[personality.ts]
        B20[host.ts]
        B21[index.ts]
    end

    subgraph Contract["@minds/runtime-contract"]
        direction LR
        RC[共享领域类型<br/>domain.ts / events.ts]
    end

    subgraph RustCrates["Rust Crates"]
        direction TB
        subgraph Core["minds-runtime (领域核心)"]
            direction LR
            AD[adapter.rs<br/>RuntimeAdapter trait]
            SV[supervisor.rs<br/>Supervisor 状态机]
            PM[pump.rs<br/>EventPump 批处理]
            BK[backoff.rs<br/>退避策略]
            GN[generation.rs<br/>代数计数器]
            SL[slots.rs<br/>会话槽位]
            SK[stuck.rs<br/>卡死检测]
            AP[approval.rs<br/>审批策略]
            HK[hooks.rs<br/>钩子]
        end
        subgraph Adapters["适配器"]
            direction LR
            OMP[minds-runtime-omp<br/>OMP 协议适配]
            SYN[minds-runtime-synthetic<br/>测试用运行时]
        end
        subgraph Services["领域服务"]
            direction LR
            GIT[minds-git]
            WS[minds-workspace]
            TM[minds-terminal]
            GB[minds-glass-broker]
            GH[minds-glass-host]
        end
    end

    subgraph Tauri["minds-desktop (Tauri 装配)"]
        direction LR
        CMD[commands/<br/>~68 Tauri 命令]
        SW[session_watcher]
        WR[warm_runtime]
    end

    subgraph External["外部进程"]
        OMP_PROC["OMP 进程<br/>(唯一活跃会话)"]
    end

    Renderer -->|"invoke() 调用"| Bridge
    Bridge -->|"@tauri-apps/api"| Tauri
    Contract -.->|"类型同步"| Renderer
    Contract -.->|"类型同步"| RustCrates
    Tauri --> Core
    Core --> Adapters
    Adapters -->|"spawn + IPC"| External
    Core --> Services
```

**当前架构的关键约束：**

| 维度                | 现状                                         |
| ------------------- | -------------------------------------------- |
| 活跃会话            | 同一时刻只有一个 OMP 进程                    |
| RuntimeAdapter 实现 | 仅 OmpAdapter + SyntheticAdapter             |
| 事件存储            | 内存中，进程退出即丢失                       |
| 能力管理            | MCP/Skills/Agents/Hooks 各自独立，无统一注册 |
| 后台任务            | 不支持，所有执行绑定到前台 UI                |
| 模型路由            | 由 OMP 进程内部控制，Minds 仅透传            |
| 权限粒度            | 路径级审批（PathRuleSet），无能力级权限      |
| Bridge 模块         | 26 个文件，约 68 个 Tauri 命令               |
| Supervisor          | 单进程管理：代数 + 退避 + 槽位               |

### 1.2 目标架构

```mermaid
graph TB
    subgraph Renderer["React 渲染层"]
        direction LR
        Features["10 个 feature 域<br/>(conversation, settings, ...)"]
        NewFeatures["新增 UI 模块"]
        NF1[trace-viewer<br/>packages/agent-trace]
        NF2[task-center]
        NF3[capability-panel]
        NF4[model-router-ui]
    end

    subgraph Bridge["Bridge 层 (扩展)"]
        direction LR
        ExistingBridge["现有 26 模块"]
        NewBridge["新增 bridge 模块"]
        NB1[trace.ts]
        NB2[tasks.ts]
        NB3[capabilities.ts]
        NB4[model-router.ts]
        NB5[context-compiler.ts]
    end

    subgraph Contract["共享类型层"]
        RC["runtime-contract<br/>(扩展 trace/task 类型)"]
        NewContract["新增共享包"]
        NC1["packages/agent-trace<br/>trace schema"]
        NC2["packages/capability-registry<br/>capability schema"]
    end

    subgraph RustCrates["Rust Crates (扩展)"]
        direction TB

        subgraph Core["minds-runtime (增强)"]
            AD2["adapter.rs<br/>+ CapabilityNegotiation<br/>+ TraceEmission<br/>+ PauseResume"]
            SV2["supervisor.rs<br/>+ 多会话管理"]
            SM["session_manager.rs<br/>并发会话调度"]
        end

        subgraph NewCrates["新增 Crates"]
            AT["crates/agent-trace<br/>SQLite 存储<br/>trace 查询引擎"]
            CR["crates/capability-registry<br/>MCP/Skills/Plugins<br/>Hooks/Agents 统一注册"]
            TC["crates/task-center<br/>Task→Run→Step→Event<br/>→Checkpoint 模型"]
            MR["crates/model-router<br/>provider/model/routing<br/>fallback/budget"]
            CC["crates/context-compiler<br/>Repo Map / AST 索引<br/>上下文压缩 / 记忆"]
        end

        ExistingCrates["现有 crates<br/>(runtime-omp, git, workspace,<br/>terminal, glass-*)"]
    end

    subgraph Tauri["minds-desktop (扩展)"]
        CMD2["扩展命令集<br/>~100+ 命令"]
        SM_CMD["SessionManager 命令<br/>多会话 CRUD"]
    end

    subgraph Storage["持久化层"]
        DB1["agent-trace.db<br/>trace spans / events"]
        DB2["tasks.db<br/>任务 / 运行 / 检查点"]
        DB3["capabilities.db<br/>注册表 / 权限"]
        DB4["context.db<br/>AST 索引 / 记忆"]
    end

    subgraph External["外部进程 (多实例)"]
        P1["OMP 会话 A"]
        P2["OMP 会话 B"]
        P3["自定义 Runtime C"]
    end

    Renderer --> Bridge
    Bridge --> Tauri
    Contract -.-> Renderer
    Contract -.-> RustCrates
    Tauri --> Core
    Core --> NewCrates
    Core --> ExistingCrates
    NewCrates --> Storage
    Core --> External
```

### 1.3 增量演进路径

```mermaid
graph LR
    P0["Phase 0<br/>奠基<br/>(已完成)"]
    P1["Phase 1<br/>Agent Trace<br/>+ 持久化"]
    P2["Phase 2<br/>Capability Registry<br/>+ 权限细化"]
    P3["Phase 3<br/>Task Center<br/>+ 后台执行"]
    P4["Phase 4<br/>Model Router<br/>+ Context Compiler"]
    P5["Phase 5<br/>多会话并发<br/>+ Pause/Resume"]

    P0 --> P1 --> P2 --> P3 --> P4 --> P5

    style P0 fill:#4a9,stroke:#333,color:#fff
    style P1 fill:#49a,stroke:#333,color:#fff
    style P2 fill:#49a,stroke:#333,color:#fff
    style P3 fill:#96a,stroke:#333,color:#fff
    style P4 fill:#96a,stroke:#333,color:#fff
    style P5 fill:#96a,stroke:#333,color:#fff
```

各 Phase 的交付物与依赖关系：

| Phase                   | 交付物                                                                                   | 前置依赖                          | 预计复杂度 |
| ----------------------- | ---------------------------------------------------------------------------------------- | --------------------------------- | ---------- |
| 1 - Agent Trace         | `crates/agent-trace` + `packages/agent-trace`，Adapter 发射 trace span，SQLite 存储      | 无（可独立开工）                  | 中         |
| 2 - Capability Registry | `crates/capability-registry`，统一 MCP/Skills/Plugins/Hooks/Agents 注册，细粒度权限      | Phase 1（trace 记录权限决策）     | 高         |
| 3 - Task Center         | `crates/task-center`，Task→Run→Step→Event→Checkpoint 模型，后台执行支持                  | Phase 1 + 2（trace + 权限）       | 高         |
| 4 - Model Router        | `crates/model-router`，provider/model/routing/fallback/budget；`crates/context-compiler` | Phase 2（能力注册提供模型元数据） | 中         |
| 5 - 多会话并发          | SessionManager 扩展，Pause/Resume 协议，多 Adapter 并发                                  | Phase 1 + 3（trace + 后台任务）   | 高         |

---

## 2. Runtime Adapter 演进方案

### 2.1 当前状态回顾

当前 `RuntimeAdapter` trait（`crates/runtime/src/adapter.rs`）：

```rust
pub trait RuntimeAdapter: Send {
    fn descriptor(&self) -> &RuntimeDescriptor;
    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError>;
    fn query(&self, query: RuntimeQuery) -> Result<RuntimeQueryResult, RuntimeError>;
    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>>;
    fn shutdown(&mut self, mode: ShutdownMode) -> Result<(), RuntimeError>;
}
```

配套组件：

- **Supervisor**：单进程管理，`GenerationCounter` 标记代数，`Backoff` 指数退避，`SessionSlots` 独占槽位
- **EventPump**：16ms 批处理，可合并事件（文本 delta、工具输出 delta），背压通过 ack 机制调节间隔
- **OmpAdapter**（`crates/runtime-omp`）：唯一的实际实现，走 `omp --mode rpc-ui` 协议
- **SyntheticAdapter**（`crates/runtime-synthetic`）：测试用，不启动进程

关键限制：

1. 同一时刻只能有一个活跃 Adapter 实例
2. Adapter 无法报告自身能力子集（Capabilities 在 Descriptor 中静态声明）
3. 无 trace 集成，事件流不持久化
4. 无后台执行——UI 关闭则执行中断
5. 无暂停/恢复协议

### 2.2 演进总览

```mermaid
graph TB
    subgraph Current["当前"]
        CA["RuntimeAdapter<br/>(5 方法)"]
        CS["Supervisor<br/>(单进程)"]
        CE["EventPump<br/>(内存批处理)"]
    end

    subgraph Target["目标"]
        TA["RuntimeAdapter v2<br/>(+ 能力协商 / trace / pause-resume)"]
        TS["SessionManager<br/>(多并发会话)"]
        TE["EventPump v2<br/>(+ trace 持久化)"]
        TT["TaskCenter<br/>(后台执行)"]
    end

    CA -->|"扩展，不重写"| TA
    CS -->|"泛化为多实例"| TS
    CE -->|"增加 sink"| TE
    TT -->|"消费 TE 的输出"| TE
```

### 2.3 变更一：能力协商（Capability Negotiation）

**动机**：当前 `Capabilities` 在 `RuntimeDescriptor` 中静态声明，Adapter 无法在运行时动态报告实际可用的能力子集。随着自定义 Runtime 的引入，不同 Runtime 的能力集差异会更大。

**Trait 变更**：

```rust
// 新增：能力协商协议

/// Adapter 在运行过程中动态报告的能力变化。
/// 与 RuntimeDescriptor.capabilities 的区别：descriptor 是静态声明的
/// "我设计上支持什么"，negotiated 是 "我现在实际能用什么"。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NegotiatedCapabilities {
    /// 当前是否可接受 submit()。例如 Runtime 正在初始化时为 false。
    pub accepting_commands: bool,
    /// 当前可用的能力子集。可以是 descriptor 声明的真子集。
    pub active: Capabilities,
    /// 当前不可用但预期将来可用的能力，附带预计就绪时间。
    pub pending: Vec<PendingCapability>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingCapability {
    pub capability: String,
    pub estimated_ready_ms: Option<u64>,
}

/// 扩展 RuntimeAdapter trait（新增方法，均有默认实现）
pub trait RuntimeAdapter: Send {
    // --- 现有方法（不变） ---
    fn descriptor(&self) -> &RuntimeDescriptor;
    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError>;
    fn query(&self, query: RuntimeQuery) -> Result<RuntimeQueryResult, RuntimeError>;
    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>>;
    fn shutdown(&mut self, mode: ShutdownMode) -> Result<(), RuntimeError>;

    // --- 新增方法 ---

    /// 报告当前实际可用的能力。默认返回 descriptor 中的静态声明。
    fn negotiated_capabilities(&self) -> NegotiatedCapabilities {
        NegotiatedCapabilities {
            accepting_commands: true,
            active: self.descriptor().capabilities.clone(),
            pending: Vec::new(),
        }
    }

    /// 主机查询 Adapter 是否支持某个特定操作。
    /// 默认实现检查 negotiated_capabilities().active。
    fn supports(&self, capability: &str) -> bool {
        let neg = self.negotiated_capabilities();
        match capability {
            "streaming" => neg.active.streaming,
            "tool_calls" => neg.active.tool_calls,
            "interrupt" => neg.active.interrupt,
            "ui_requests" => neg.active.ui_requests,
            "approvals" => neg.active.approvals,
            "session_list" => neg.active.session_list,
            "subagents" => neg.active.subagents,
            "model_switch" => neg.active.model_switch,
            _ => false,
        }
    }
}
```

**Supervisor 变更**：

```rust
impl Supervisor {
    /// 在 process_ready 之后，检查 negotiated_capabilities 并记录。
    /// 如果关键能力缺失（如 accepting_commands == false），进入等待状态。
    pub fn capabilities_reported(
        &mut self,
        process_id: ProcessId,
        caps: NegotiatedCapabilities,
    ) -> CapabilitiesDecision {
        // 记录到当前 generation 的元数据中
        // 如果 accepting_commands == false，标记为 initializing
        // UI 可据此显示 "正在连接..." 而非直接进入可交互状态
        todo!()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapabilitiesDecision {
    /// 能力完整，可以接受用户输入。
    Ready,
    /// 能力部分就绪，某些操作暂时不可用。
    PartialReady { missing: Vec<String> },
    /// 正在初始化，需要等待。
    Initializing,
}
```

**Tauri 命令层变更**：

```rust
// 新增命令
#[tauri::command]
async fn adapter_capabilities(
    state: State<'_, AppState>,
) -> Result<NegotiatedCapabilitiesDto, CommandError> {
    // 返回当前活跃 Adapter 的协商能力
}

// 事件：能力变化时推送给前端
// 通过现有的 session-events.ts 通道推送
```

**迁移路径**：所有新方法均有默认实现，现有 OmpAdapter 和 SyntheticAdapter 无需修改即可编译通过。逐步为 OmpAdapter 添加真实的能力报告逻辑。

### 2.4 变更二：Trace 集成

**动机**：当前事件流仅在内存中存在，进程退出即丢失。Agent Trace 系统（详见 [13-agent-trace-research.md](./13-agent-trace-research.md)）需要 Adapter 在事件产生时同步发射 trace span。

**Trait 变更**：

```rust
// 新增：trace 发射协议

/// Adapter 产生的 trace 事件。与 RuntimeEvent 的区别：
/// - RuntimeEvent 是实时的、面向 UI 的
/// - TraceSpan 是持久的、面向分析和回溯的
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceSpan {
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub session_id: String,
    pub turn_id: Option<String>,
    pub kind: TraceSpanKind,
    pub started_at: i64,     // Unix 毫秒时间戳
    pub ended_at: Option<i64>,
    pub attributes: HashMap<String, serde_json::Value>,
    pub events: Vec<TraceEvent>,
    pub status: TraceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TraceSpanKind {
    Turn,
    ToolCall,
    ModelRequest,
    Approval,
    Subagent,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceEvent {
    pub name: String,
    pub timestamp: i64,
    pub attributes: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TraceStatus {
    Unset,
    Ok,
    Error { message: String },
}

/// Trace 事件接收器——Adapter 将 trace span 发送到此处。
/// 由 crates/agent-trace 实现持久化。
pub trait TraceSink: Send + Sync {
    fn emit_span(&self, span: TraceSpan);
    fn emit_event(&self, span_id: &str, event: TraceEvent);
    fn finish_span(&self, span_id: &str, status: TraceStatus, ended_at: i64);
}

/// 无操作的 TraceSink，用于不需要 trace 的场景。
pub struct NoopTraceSink;
impl TraceSink for NoopTraceSink {
    fn emit_span(&self, _span: TraceSpan) {}
    fn emit_event(&self, _span_id: &str, _event: TraceEvent) {}
    fn finish_span(&self, _span_id: &str, _status: TraceStatus, _ended_at: i64) {}
}

/// 扩展 RuntimeAdapter trait
pub trait RuntimeAdapter: Send {
    // --- 现有方法（不变） ---
    // ...

    // --- 新增方法 ---

    /// 注入 trace sink。由 Supervisor 在 spawn 后调用。
    /// 默认实现忽略 sink（不产生 trace）。
    fn set_trace_sink(&mut self, sink: Arc<dyn TraceSink>) {
        let _ = sink;
    }

    /// 将 RuntimeEvent 转换为 trace span。
    /// 默认实现覆盖主要事件类型；Adapter 可覆写以添加特定属性。
    fn event_to_trace(&self, event: &RuntimeEvent) -> Option<TraceSpan> {
        // 默认转换逻辑：
        // - TurnStarted → TraceSpanKind::Turn
        // - ToolCall(Started) → TraceSpanKind::ToolCall
        // - MessageUpdated(Assistant) → 附加到当前 Turn span
        // - 其他 → None（不产生 trace）
        todo!("default conversion logic")
    }
}
```

**Supervisor 变更**：

```rust
impl Supervisor {
    /// 在构造时接受 TraceSink。
    /// process_ready 后，将 sink 注入到 Adapter。
    pub fn new_with_trace(
        policy: BackoffPolicy,
        trace_sink: Arc<dyn TraceSink>,
    ) -> Self {
        // trace_sink 存储在 Supervisor 中
        // process_ready 时调用 adapter.set_trace_sink(sink.clone())
        todo!()
    }
}
```

**EventPump 变更**：

```rust
impl EventPump {
    /// 扩展：在 flush 时，将事件批量发送到 trace sink。
    /// 这确保 trace 记录与 UI 看到的事件完全一致。
    pub fn flush_with_trace(
        &mut self,
        now: Instant,
        trace_sink: &dyn TraceSink,
        session_id: &str,
    ) -> Option<EventBatch> {
        let batch = self.flush(now)?;
        // 将 batch 中的事件异步写入 trace
        for event in &batch.events {
            // 转换为 trace span 并 emit
        }
        Some(batch)
    }
}
```

**Tauri 命令层变更**：

```rust
// 新增命令（由 crates/agent-trace 提供查询接口）
#[tauri::command]
async fn trace_list_sessions(
    state: State<'_, AppState>,
) -> Result<Vec<TraceSessionSummary>, CommandError> { }

#[tauri::command]
async fn trace_get_turns(
    state: State<'_, AppState>,
    session_id: String,
    limit: Option<u32>,
) -> Result<Vec<TraceTurnDto>, CommandError> { }

#[tauri::command]
async fn trace_get_span(
    state: State<'_, AppState>,
    span_id: String,
) -> Result<TraceSpanDto, CommandError> { }
```

**迁移路径**：

1. 新增 `TraceSink` trait 和 `NoopTraceSink`（零影响）
2. 在 `RuntimeAdapter` 上添加 `set_trace_sink` 和 `event_to_trace`（默认实现，零影响）
3. 实现 `crates/agent-trace` 的 SQLite TraceSink
4. Supervisor 集成：在 `new_with_trace` 中注入 sink
5. OmpAdapter 覆写 `event_to_trace` 以添加 OMP 特有的属性

### 2.5 变更三：多并发会话（Session Manager）

**动机**：当前 Supervisor 管理单个进程。目标架构需要同时运行多个 Runtime 会话（例如：一个 OMP 处理代码任务，另一个处理文档任务）。

**新增组件**：

```rust
// crates/runtime/src/session_manager.rs

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// 会话元数据。
#[derive(Debug, Clone)]
pub struct SessionEntry {
    pub session_id: String,
    pub adapter_id: String,
    pub process_id: ProcessId,
    pub generation: u64,
    pub phase: SupervisorPhase,
    pub started_at: std::time::Instant,
    pub label: Option<String>,
}

/// 管理多个并发 Supervisor 实例。
/// 每个 Supervisor 管理一个 Runtime 进程及其会话。
pub struct SessionManager {
    /// session_id → Supervisor 实例
    supervisors: HashMap<String, SupervisorHandle>,
    /// 全局配置
    config: SessionManagerConfig,
}

/// Supervisor 的线程安全句柄。
pub struct SupervisorHandle {
    supervisor: Arc<RwLock<Supervisor>>,
    adapter: Arc<RwLock<Box<dyn RuntimeAdapter>>>,
    pump: Arc<RwLock<EventPump>>,
    trace_sink: Arc<dyn TraceSink>,
}

#[derive(Debug, Clone)]
pub struct SessionManagerConfig {
    /// 最大并发会话数。
    pub max_concurrent_sessions: usize,
    /// 每个会话的默认退避策略。
    pub default_backoff: BackoffPolicy,
}

impl Default for SessionManagerConfig {
    fn default() -> Self {
        Self {
            max_concurrent_sessions: 4,
            default_backoff: BackoffPolicy::default(),
        }
    }
}

impl SessionManager {
    pub fn new(config: SessionManagerConfig) -> Self {
        Self {
            supervisors: HashMap::new(),
            config,
        }
    }

    /// 启动一个新的会话。
    pub async fn spawn_session(
        &mut self,
        session_id: &str,
        adapter: Box<dyn RuntimeAdapter>,
        trace_sink: Arc<dyn TraceSink>,
    ) -> Result<(), SessionManagerError> {
        if self.supervisors.len() >= self.config.max_concurrent_sessions {
            return Err(SessionManagerError::MaxSessionsReached);
        }
        if self.supervisors.contains_key(session_id) {
            return Err(SessionManagerError::SessionExists(session_id.into()));
        }

        let mut supervisor = Supervisor::new_with_trace(
            self.config.default_backoff,
            trace_sink.clone(),
        );
        supervisor.start();

        let handle = SupervisorHandle {
            supervisor: Arc::new(RwLock::new(supervisor)),
            adapter: Arc::new(RwLock::new(adapter)),
            pump: Arc::new(RwLock::new(EventPump::new())),
            trace_sink,
        };

        self.supervisors.insert(session_id.into(), handle);
        Ok(())
    }

    /// 终止一个会话。
    pub async fn stop_session(
        &mut self,
        session_id: &str,
        mode: ShutdownMode,
    ) -> Result<(), SessionManagerError> { }

    /// 获取所有活跃会话的摘要。
    pub fn list_sessions(&self) -> Vec<SessionEntry> { }

    /// 获取特定会话的句柄。
    pub fn get_session(
        &self,
        session_id: &str,
    ) -> Option<&SupervisorHandle> { }

    /// 将命令路由到正确的会话。
    pub async fn route_command(
        &self,
        session_id: &str,
        command: HostCommand,
    ) -> Result<(), SessionManagerError> { }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionManagerError {
    MaxSessionsReached,
    SessionExists(String),
    SessionNotFound(String),
    AdapterError(String),
}
```

**Supervisor 变更**：

```rust
// Supervisor 本身不需要大改——它的单进程语义是正确的抽象。
// 变化在于从 "全局唯一" 变成 "SessionManager 管理的多个实例之一"。

impl Supervisor {
    /// 新增：携带 session_id 上下文的事件退出处理。
    /// 用于 SessionManager 在进程退出时做路由决策。
    pub fn process_exited_with_context(
        &mut self,
        process_id: ProcessId,
        uptime: Duration,
        session_id: &str,
    ) -> SupervisorExitReport {
        let action = self.process_exited(process_id, uptime);
        SupervisorExitReport {
            session_id: session_id.into(),
            action,
            phase: self.phase(),
            should_notify_ui: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SupervisorExitReport {
    pub session_id: String,
    pub action: SupervisorAction,
    pub phase: SupervisorPhase,
    pub should_notify_ui: bool,
}
```

**Tauri 命令层变更**：

```rust
// 现有命令需要增加 session_id 参数
// 迁移策略：保持现有单参数命令作为 "默认会话" 的快捷方式

// 新增多会话命令
#[tauri::command]
async fn sessions_list_active(
    state: State<'_, AppState>,
) -> Result<Vec<ActiveSessionDto>, CommandError> { }

#[tauri::command]
async fn sessions_spawn(
    state: State<'_, AppState>,
    session_id: String,
    runtime_kind: Option<String>,
) -> Result<(), CommandError> { }

#[tauri::command]
async fn sessions_stop(
    state: State<'_, AppState>,
    session_id: String,
    force: Option<bool>,
) -> Result<(), CommandError> { }

// 现有命令的扩展版本（带 session_id）
#[tauri::command]
async fn submit_command_v2(
    state: State<'_, AppState>,
    session_id: String,
    command: HostCommandDto,
) -> Result<(), CommandError> { }
```

**前端 Bridge 变更**：

```typescript
// 新增 bridge 模块：apps/desktop/src/bridge/session-manager.ts

export interface ActiveSessionDto {
	sessionId: string;
	adapterId: string;
	phase: "stopped" | "running" | "restarting" | "failed";
	uptime: number;
	label: string | null;
}

export function listActiveSessions(): Promise<ActiveSessionDto[]> {
	return invoke("sessions_list_active");
}

export function spawnSession(sessionId: string, runtimeKind?: string): Promise<void> {
	return invoke("sessions_spawn", { sessionId, runtimeKind });
}

export function stopSession(sessionId: string, force?: boolean): Promise<void> {
	return invoke("sessions_stop", { sessionId, force });
}
```

**迁移路径**：

1. 新增 `SessionManager` 和 `SupervisorHandle`（新代码，不影响现有逻辑）
2. 新增 Tauri 命令（`sessions_*` 前缀）
3. 前端添加 session-manager bridge
4. 现有命令继续工作于 "默认会话"（向后兼容）
5. 逐步将 UI 切换到显式 session_id 路由

### 2.6 变更四：后台执行支持

**动机**：当前所有执行绑定到前台 UI。关闭窗口或切换会话会中断正在进行的任务。目标架构需要支持 "fire and forget" 式的后台执行。

**Trait 变更**：

```rust
// 新增：后台执行协议

/// 执行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMode {
    /// 前台：UI 连接中，事件实时推送。
    Foreground,
    /// 后台：无 UI 连接，事件仅写入 trace 和 task 存储。
    Background,
}

/// 扩展 RuntimeAdapter trait
pub trait RuntimeAdapter: Send {
    // --- 现有方法（不变） ---
    // ...

    // --- 新增方法 ---

    /// 切换执行模式。
    /// Background 模式下，Adapter 应：
    /// - 继续处理已提交的任务
    /// - 不产生 UI 事件（或降低事件频率）
    /// - 将所有输出写入 trace sink
    /// 默认实现为空操作（不支持后台执行）。
    fn set_execution_mode(&mut self, mode: ExecutionMode) -> Result<(), RuntimeError> {
        let _ = mode;
        Err(RuntimeError::Unsupported(
            "background execution".into(),
        ))
    }

    /// 查询当前执行模式。
    fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Foreground
    }

    /// 查询 Adapter 是否支持后台执行。
    fn supports_background(&self) -> bool {
        false
    }
}
```

**Task Center 集成**：

```rust
// crates/task-center/src/lib.rs（概要）

/// 后台任务的生命周期。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskStatus {
    Pending,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

/// 一个后台任务。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub session_id: String,
    pub title: String,
    pub status: TaskStatus,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub steps: Vec<TaskStep>,
    pub checkpoints: Vec<TaskCheckpoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStep {
    pub id: String,
    pub kind: String,
    pub status: TaskStatus,
    pub trace_span_id: Option<String>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCheckpoint {
    pub id: String,
    pub label: String,
    pub created_at: i64,
    pub snapshot: serde_json::Value,
}

/// TaskCenter 管理后台任务的生命周期。
pub struct TaskCenter {
    db: Arc<AgentTraceDb>,  // 复用 agent-trace 的 SQLite
    session_manager: Arc<RwLock<SessionManager>>,
}

impl TaskCenter {
    /// 创建一个后台任务。
    pub async fn create_task(
        &self,
        session_id: &str,
        title: &str,
        initial_command: HostCommand,
    ) -> Result<Task, TaskError> {
        // 1. 在 DB 中创建 task 记录
        // 2. 通过 SessionManager 获取或创建 session
        // 3. 将 session 切换到 Background 模式
        // 4. 提交 initial_command
        // 5. 返回 task 句柄
        todo!()
    }

    /// 查询任务状态。
    pub async fn get_task(&self, task_id: &str) -> Result<Task, TaskError> { }

    /// 列出所有任务。
    pub async fn list_tasks(
        &self,
        status_filter: Option<TaskStatus>,
    ) -> Result<Vec<Task>, TaskError> { }

    /// 恢复任务到前台。
    pub async fn foreground_task(
        &self,
        task_id: &str,
    ) -> Result<(), TaskError> {
        // 将 session 切回 Foreground 模式
        todo!()
    }

    /// 取消任务。
    pub async fn cancel_task(&self, task_id: &str) -> Result<(), TaskError> { }
}
```

**Tauri 命令层变更**：

```rust
#[tauri::command]
async fn task_create(
    state: State<'_, AppState>,
    session_id: String,
    title: String,
    command: HostCommandDto,
) -> Result<TaskDto, CommandError> { }

#[tauri::command]
async fn task_list(
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<Vec<TaskDto>, CommandError> { }

#[tauri::command]
async fn task_foreground(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), CommandError> { }

#[tauri::command]
async fn task_cancel(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), CommandError> { }
```

**迁移路径**：

1. `ExecutionMode` 和 `set_execution_mode` 添加到 trait（默认返回 Unsupported，零影响）
2. OmpAdapter 实现后台模式（OMP 本身支持无 TTY 运行）
3. 实现 `crates/task-center`
4. 前端添加 task-center bridge 和 UI

### 2.7 变更五：暂停/恢复协议（Pause/Resume）

**动机**：用户可能需要暂停一个正在运行的任务（例如等待输入、节省资源），稍后恢复。这在后台执行场景中尤其重要。

**Trait 变更**：

```rust
// 新增：暂停/恢复协议

/// 暂停/恢复操作的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PauseResult {
    /// 已成功暂停。
    Paused,
    /// 已在暂停中。
    AlreadyPaused,
    /// 无法暂停（例如正在等待 UI 响应）。
    NotPausable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeResult {
    /// 已成功恢复。
    Resumed,
    /// 未在暂停中。
    NotPaused,
    /// 无法恢复（例如依赖的资源已不可用）。
    NotResumable { reason: String },
}

/// 扩展 RuntimeAdapter trait
pub trait RuntimeAdapter: Send {
    // --- 现有方法（不变） ---
    // ...

    // --- 新增方法 ---

    /// 暂停当前执行。
    /// 默认实现返回 NotPausable。
    fn pause(&self) -> Result<PauseResult, RuntimeError> {
        Ok(PauseResult::NotPausable {
            reason: "this adapter does not support pause".into(),
        })
    }

    /// 恢复执行。
    /// 默认实现返回 NotPaused。
    fn resume(&self) -> Result<ResumeResult, RuntimeError> {
        Ok(ResumeResult::NotPaused)
    }

    /// 查询当前是否处于暂停状态。
    fn is_paused(&self) -> bool {
        false
    }
}
```

**Supervisor 变更**：

```rust
/// 新增 SupervisorPhase 变体
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupervisorPhase {
    Stopped,
    Running,
    Restarting,
    Failed,
    Paused,    // 新增
}

impl Supervisor {
    /// 暂停当前会话。
    pub fn pause(&mut self) -> Result<PauseResult, RuntimeError> {
        // 委托给 adapter
        // 成功后将 phase 设为 Paused
        todo!()
    }

    /// 恢复当前会话。
    pub fn resume(&mut self) -> Result<ResumeResult, RuntimeError> {
        // 委托给 adapter
        // 成功后将 phase 恢复为 Running
        todo!()
    }
}
```

**Tauri 命令层变更**：

```rust
#[tauri::command]
async fn session_pause(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<String, CommandError> { }

#[tauri::command]
async fn session_resume(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<String, CommandError> { }
```

**迁移路径**：

1. 新增 `PauseResult`/`ResumeResult` 类型和 trait 方法（默认实现，零影响）
2. Supervisor 添加 `Paused` phase
3. OmpAdapter 实现暂停/恢复（通过 OMP 的信号机制或协议扩展）
4. 前端添加暂停/恢复按钮

### 2.8 完整 Trait 定义（演进后）

将所有变更合并后的完整 `RuntimeAdapter` trait：

```rust
/// RuntimeAdapter v2 —— 演进后的完整定义。
///
/// 所有新增方法均有默认实现，确保现有 Adapter 零修改编译。
pub trait RuntimeAdapter: Send {
    // ── 核心方法（不变） ──────────────────────────────
    fn descriptor(&self) -> &RuntimeDescriptor;
    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError>;
    fn query(&self, query: RuntimeQuery) -> Result<RuntimeQueryResult, RuntimeError>;
    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>>;
    fn shutdown(&mut self, mode: ShutdownMode) -> Result<(), RuntimeError>;

    // ── 能力协商 ─────────────────────────────────────
    fn negotiated_capabilities(&self) -> NegotiatedCapabilities { /* ... */ }
    fn supports(&self, capability: &str) -> bool { /* ... */ }

    // ── Trace 集成 ───────────────────────────────────
    fn set_trace_sink(&mut self, sink: Arc<dyn TraceSink>) { /* ... */ }
    fn event_to_trace(&self, event: &RuntimeEvent) -> Option<TraceSpan> { /* ... */ }

    // ── 后台执行 ─────────────────────────────────────
    fn set_execution_mode(&mut self, mode: ExecutionMode) -> Result<(), RuntimeError> { /* ... */ }
    fn execution_mode(&self) -> ExecutionMode { /* ... */ }
    fn supports_background(&self) -> bool { /* ... */ }

    // ── 暂停/恢复 ────────────────────────────────────
    fn pause(&self) -> Result<PauseResult, RuntimeError> { /* ... */ }
    fn resume(&self) -> Result<ResumeResult, RuntimeError> { /* ... */ }
    fn is_paused(&self) -> bool { /* ... */ }
}
```

### 2.9 演进后的组件交互

```mermaid
sequenceDiagram
    participant UI as React UI
    participant Bridge as Bridge 层
    participant Tauri as Tauri 命令层
    participant SM as SessionManager
    participant SV as Supervisor
    participant AD as RuntimeAdapter
    participant TS as TraceSink
    participant TC as TaskCenter
    participant DB as SQLite

    Note over UI,DB: 场景 1：前台交互（现有流程，不变）
    UI->>Bridge: submitPrompt(text)
    Bridge->>Tauri: invoke("submit_command", ...)
    Tauri->>SM: route_command(session_id, cmd)
    SM->>SV: forward to active supervisor
    SV->>AD: submit(command)
    AD->>AD: event_to_trace(event)
    AD->>TS: emit_span(span)
    TS->>DB: INSERT INTO trace_spans
    AD-->>SV: RuntimeEvent (via Receiver)
    SV-->>Tauri: EventBatch (via EventPump)
    Tauri-->>Bridge: event listener
    Bridge-->>UI: update store

    Note over UI,DB: 场景 2：后台任务
    UI->>Bridge: createTask(title, command)
    Bridge->>Tauri: invoke("task_create", ...)
    Tauri->>TC: create_task(session_id, title, cmd)
    TC->>SM: get_or_create_session(session_id)
    TC->>AD: set_execution_mode(Background)
    TC->>AD: submit(command)
    TC->>DB: INSERT INTO tasks
    TC-->>UI: TaskDto (id, status: Running)

    Note over UI,DB: 场景 3：暂停与恢复
    UI->>Bridge: pauseSession(sessionId)
    Bridge->>Tauri: invoke("session_pause", ...)
    Tauri->>SM: get_session(session_id)
    SM->>SV: pause()
    SV->>AD: pause()
    AD-->>SV: PauseResult::Paused
    SV->>SV: phase = Paused
    SV-->>UI: phase update event

    Note over UI,DB: 场景 4：恢复后台任务到前台
    UI->>Bridge: foregroundTask(taskId)
    Bridge->>Tauri: invoke("task_foreground", ...)
    Tauri->>TC: foreground_task(task_id)
    TC->>AD: set_execution_mode(Foreground)
    TC->>DB: UPDATE tasks SET status = 'running'
    TC-->>UI: event stream reconnects
```

### 2.10 实施优先级与依赖矩阵

```mermaid
graph LR
    A["变更 1<br/>能力协商"] --> B["变更 2<br/>Trace 集成"]
    A --> C["变更 3<br/>多并发会话"]
    B --> D["变更 4<br/>后台执行"]
    C --> D
    D --> E["变更 5<br/>暂停/恢复"]

    style A fill:#4a9,stroke:#333,color:#fff
    style B fill:#49a,stroke:#333,color:#fff
    style C fill:#49a,stroke:#333,color:#fff
    style D fill:#96a,stroke:#333,color:#fff
    style E fill:#96a,stroke:#333,color:#fff
```

| 优先级 | 变更       | 独立可施工 | 风险                        | 预估工作量 |
| ------ | ---------- | ---------- | --------------------------- | ---------- |
| P0     | 能力协商   | 是         | 低（纯添加，默认实现）      | 2-3 天     |
| P0     | Trace 集成 | 是         | 中（需 SQLite schema 设计） | 5-7 天     |
| P1     | 多并发会话 | 是         | 高（并发安全、资源管理）    | 7-10 天    |
| P2     | 后台执行   | 需 P0 + P1 | 中（依赖 trace + 会话管理） | 5-7 天     |
| P2     | 暂停/恢复  | 需 P1      | 中（协议设计需与 OMP 对齐） | 3-5 天     |

### 2.11 不变量与约束

在整个演进过程中，以下不变量必须保持：

1. **零破坏性变更**：所有新增 trait 方法必须有默认实现，现有 Adapter 无需修改即可编译。
2. **OMP 零感知**：OMP 的 wire 类型只出现在 `crates/runtime-omp`，新增的 trace/task/capability 类型属于 Minds 领域层。
3. **依赖方向**：`apps/desktop/src` → `packages/*`；`src-tauri` → `crates/*`；`crates/*` 不依赖 `tauri`。
4. **事件顺序**：EventPump 的合并逻辑不得改变事件的全序关系，trace 记录必须与 UI 看到的事件一致。
5. **单进程语义**：每个 Supervisor 仍然只管理一个进程。并发通过 SessionManager 管理多个 Supervisor 实现。
6. **类型同步**：新增的共享类型（TraceSpan、Task 等）需要在 `packages/` 中有对应的 TypeScript 定义，通过 serde rename 保持 wire 兼容。

### 2.12 测试策略

每个变更的测试要求：

| 变更       | 单元测试                                       | 集成测试                          | 迁移测试                        |
| ---------- | ---------------------------------------------- | --------------------------------- | ------------------------------- |
| 能力协商   | NegotiatedCapabilities 序列化、supports() 逻辑 | OmpAdapter 报告真实能力           | 现有测试全部通过                |
| Trace 集成 | TraceSpan 转换逻辑、NoopTraceSink              | SQLite 读写、EventPump trace 输出 | 无 trace sink 时行为不变        |
| 多并发会话 | SessionManager CRUD、并发安全                  | 两个 OMP 进程并行运行             | 单会话命令继续工作              |
| 后台执行   | ExecutionMode 切换、TaskCenter 状态机          | 后台任务完成回调                  | 前台模式行为不变                |
| 暂停/恢复  | PauseResult/ResumeResult、phase 转换           | OMP 暂停/恢复实际效果             | 不支持暂停的 Adapter 返回默认值 |

### 2.13 风险与缓解

| 风险                        | 影响                | 缓解措施                                                           |
| --------------------------- | ------------------- | ------------------------------------------------------------------ |
| OMP 不支持后台模式          | 变更 4 无法完全实施 | 通过 `supports_background()` 检测，降级为前台模式                  |
| 多会话内存压力              | 系统资源耗尽        | `SessionManagerConfig.max_concurrent_sessions` 硬限制              |
| Trace 数据增长              | SQLite 文件过大     | 自动清理策略：保留 N 天，超出的归档或压缩                          |
| 暂停/恢复与 OMP 协议不兼容  | 变更 5 受阻         | 先调研 OMP 的信号机制；不兼容则仅支持 "逻辑暂停"（停止发送新命令） |
| 并发 Adapter 的事件路由混乱 | UI 显示错乱         | 每个 Session 有独立的 EventPump 和事件通道，通过 session_id 隔离   |
