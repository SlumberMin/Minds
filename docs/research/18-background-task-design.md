# 18. Background Task Center 设计

> 2026-12-20 · 设计方案
> 状态：草案，待 ADR
> 前置研究：[OpenHands 深度研究](12-openhands-deep-research.md)§2-§3、[Phase 1 技术对照表](15-phase1-technology-comparison.md)§2 缺口 2
> 依赖：[Capability Registry 设计](17-capability-registry-design.md)（可选，用于能力权限检查）

---

## 1. 问题

Minds 当前的任务生命周期完全绑定在对话窗口上：

- 用户在一个会话中发送 prompt，OMP 运行时开始执行
- 执行期间窗口必须保持打开——用户不能关闭对话去做别的事
- 如果运行时崩溃（`StopReason::Crashed`），supervisor 可以重启，但对话上下文丢失
- 没有"后台运行"的概念——所有任务都是前台同步的
- 没有任务重试机制——失败就是失败

OpenHands 的研究揭示了成熟的后台任务架构（参见 [12-openhands-deep-research.md](12-openhands-deep-research.md) §2-§3）：

- 11 态 `AgentState` 枚举（含 `rate_limited`、`awaiting_confirmation`）
- Pause/Resume API
- Append-only EventLog
- Session recovery

Minds 已有部分基础设施可以复用：

| 已有                 | 位置                                                              | 可复用点                                                   |
| -------------------- | ----------------------------------------------------------------- | ---------------------------------------------------------- |
| Supervisor 状态机    | `crates/runtime/src/supervisor.rs`                                | 崩溃重启、generation 计数、backoff 策略                    |
| RuntimeAdapter trait | `crates/runtime/src/adapter.rs`                                   | submit/query/shutdown 接口                                 |
| 领域事件             | `crates/runtime/src/domain.rs`                                    | RuntimeEvent 枚举（TurnStarted, ToolCall, TurnYielded 等） |
| EventPump            | `crates/runtime/src/pump.rs`                                      | 批量事件转发、背压控制                                     |
| Hook 系统            | `crates/runtime/src/hooks.rs`                                     | 生命周期事件（SessionStart, PreToolUse 等）                |
| 审批系统             | `crates/runtime/src/approval.rs` + `crates/runtime/src/domain.rs` | UiRequest::Approval 流程                                   |

**缺失的：**

- 任务抽象（独立于对话的执行单元）
- 持久化状态（应用关闭后恢复）
- 暂停/恢复机制
- 后台执行（不绑定 UI 窗口）
- 重试策略

## 2. 设计原则

1. **任务 ≠ 对话。** 对话是用户与运行时的交互式会话；任务是独立于 UI 的执行单元。一个任务可以产出一段对话，但任务的生命周期不依赖对话窗口。
2. **复用 Supervisor，不重写。** 现有的 `Supervisor` 已经处理了崩溃重启、generation 计数、进程槽位。Background Task 在 Supervisor 之上增加任务编排层，不替代它。
3. **事件溯源（Event Sourcing）。** 任务状态通过追加事件推导，不直接修改状态字段。这让崩溃恢复变得简单——重放事件即可恢复状态。
4. **SQLite 持久化。** 与 [Capability Registry](17-capability-registry-design.md) 共用同一个 SQLite 数据库文件（`<app_data_dir>/minds.db`），不同的表。
5. **渐进式复杂度。** Phase 1 只支持"后台运行一个 prompt 并等待完成"。Phase 2 加入暂停/恢复。Phase 3 加入多步骤工作流。

## 3. 数据模型

### 3.1 层级结构

```
Task（任务）
 └── Run（执行）
      ├── Step（步骤）
      │    └── Event（事件，append-only）
      └── Checkpoint（检查点，用于恢复）
```

### 3.2 Task

```rust
// crates/task-center/src/types.rs

use serde::{Deserialize, Serialize};

/// 任务唯一标识
pub type TaskId = String;
/// 单次执行唯一标识
pub type RunId = String;
/// 步骤唯一标识
pub type StepId = String;

/// 用户的任务——跨 Run 持久化。
/// 一个 Task 可以有多个 Run（重试），但同一时间最多一个 active Run。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: TaskId,
    /// 用户描述的任务目标（自然语言）
    pub goal: String,
    /// 创建时间（Unix 秒）
    pub created_at: i64,
    /// 最后修改时间
    pub updated_at: i64,
    /// 来源会话 ID（如果从对话创建）
    pub source_session_id: Option<String>,
    /// 任务状态
    pub status: TaskStatus,
    /// 优先级
    pub priority: TaskPriority,
    /// 关联的能力 ID（从 Capability Registry 查）
    pub required_capabilities: Vec<String>,
    /// 用户定义的标签
    pub tags: Vec<String>,
    /// 最大重试次数（0 = 不重试）
    pub max_retries: u32,
    /// 当前重试次数
    pub retry_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskStatus {
    /// 已创建，等待调度
    Pending,
    /// 正在执行（有 active Run）
    Running,
    /// 用户主动暂停
    Paused,
    /// 等待用户审批
    AwaitingApproval,
    /// 等待用户输入
    AwaitingInput,
    /// 成功完成
    Completed,
    /// 执行失败（已耗尽重试）
    Failed,
    /// 用户取消
    Cancelled,
    /// 被限流，等待冷却
    RateLimited,
}

impl TaskStatus {
    /// 是否处于活跃状态（任务仍在进行）
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Running
                | Self::Paused
                | Self::AwaitingApproval
                | Self::AwaitingInput
                | Self::RateLimited
        )
    }

    /// 是否为终态
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskPriority {
    Low,
    Normal,
    High,
}
```

### 3.3 Run

```rust
/// 一次执行尝试。Task 失败后重试会创建新的 Run。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: RunId,
    pub task_id: TaskId,
    /// 第几次执行（从 1 开始）
    pub attempt: u32,
    /// 运行时 session ID（OMP 分配的）
    pub session_id: Option<String>,
    /// 开始时间
    pub started_at: i64,
    /// 结束时间（未完成时为 None）
    pub ended_at: Option<i64>,
    /// Run 的状态
    pub status: RunStatus,
    /// 结束原因
    pub outcome: Option<RunOutcome>,
    /// Supervisor generation（崩溃重启时递增）
    pub generation: u64,
    /// 使用的模型
    pub model: Option<String>,
    /// 使用的 Agent
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunStatus {
    /// 正在分配运行时
    Starting,
    /// 正在执行
    Running,
    /// 暂停中（checkpoint 已保存）
    Paused,
    /// 等待审批
    AwaitingApproval,
    /// 等待用户输入
    AwaitingInput,
    /// 被限流
    RateLimited,
    /// 成功完成
    Completed,
    /// 失败
    Failed,
    /// 被取消
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunOutcome {
    Success,
    /// 运行时崩溃
    Crashed,
    /// 超时
    TimedOut,
    /// 用户取消
    Cancelled,
    /// 限流
    RateLimited,
    /// 错误
    Error,
}
```

### 3.4 Step

```rust
/// Run 内的一个工作单元。
/// 对于简单的 prompt 任务，一个 Run 只有一个 Step。
/// 对于多步骤工作流（Phase 3），一个 Run 可以有多个 Step。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: StepId,
    pub run_id: RunId,
    pub task_id: TaskId,
    /// 步骤序号（从 0 开始）
    pub sequence: u32,
    /// 步骤描述
    pub description: String,
    /// 步骤状态
    pub status: StepStatus,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// 步骤输入（JSON）
    pub input: Option<String>,
    /// 步骤输出（JSON）
    pub output: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
}
```

### 3.5 Event

```rust
/// Append-only 事件。任务状态通过事件序列推导。
/// 这是 OpenHands EventLog 设计在 Minds 的适配。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskEvent {
    /// 自增 ID，保证全局顺序
    pub id: i64,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub timestamp: i64,
    pub kind: TaskEventKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum TaskEventKind {
    // ── 生命周期事件 ──
    TaskCreated { goal: String },
    RunStarted { attempt: u32 },
    RunPaused { reason: String },
    RunResumed,
    RunCompleted { outcome: RunOutcome },
    TaskCompleted,
    TaskFailed { reason: String },
    TaskCancelled { reason: Option<String> },

    // ── 运行时事件（从 RuntimeEvent 映射） ──
    TurnStarted { turn_id: String },
    MessageUpdated {
        message_id: String,
        role: String,
        text_delta: Option<String>,
    },
    ToolCallStarted {
        call_id: String,
        tool: String,
        input: Option<String>,
    },
    ToolCallFinished {
        call_id: String,
        tool: String,
        output: Option<String>,
        exit_code: Option<i32>,
    },
    ApprovalRequested {
        request_id: String,
        title: String,
        tool: String,
    },
    ApprovalGranted { request_id: String },
    ApprovalDenied { request_id: String, reason: Option<String> },
    TurnCompleted {
        turn_id: String,
        input_tokens: i64,
        output_tokens: i64,
        cost: f64,
    },

    // ── 系统事件 ──
    CheckpointSaved { checkpoint_id: String },
    RateLimited { retry_after_ms: u64 },
    Error { message: String, recoverable: bool },
    Notice { level: String, message: String },
}
```

**设计决策：为什么不用 RuntimeEvent 直接存？**

RuntimeEvent 是 UI 的实时推送协议，包含 UI 专属字段（如 `UiRequest` 的各种变体）。Task Event 是持久化的执行记录，需要的是精简的、自描述的字段。两者职责不同：RuntimeEvent 驱动 UI 渲染，TaskEvent 驱动状态恢复和审计。在 runtime event pump 和 task event log 之间需要一个映射层。

### 3.6 Checkpoint

```rust
/// 可恢复的状态快照。
/// 暂停任务时保存 checkpoint，恢复时从最近的 checkpoint 重建。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: String,
    pub run_id: RunId,
    pub task_id: TaskId,
    /// 保存时间
    pub saved_at: i64,
    /// 序列化的状态快照
    /// 具体内容由运行时决定——OMP 的 checkpoint 包含对话历史、
    /// 工具状态等。Minds 只负责存储和恢复，不解析内容。
    pub state_blob: Vec<u8>,
    /// 关联的最后一个事件 ID（恢复后从这里继续）
    pub last_event_id: i64,
    /// checkpoint 来源
    pub source: CheckpointSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheckpointSource {
    /// 用户主动暂停时保存
    UserPause,
    /// 应用关闭时自动保存
    AppShutdown,
    /// 运行时周期性保存
    Periodic,
    /// 步骤边界保存（多步骤任务）
    StepBoundary,
}
```

## 4. 状态机

### 4.1 Task 状态机

```mermaid
stateDiagram-v2
    [*] --> Pending : 创建任务

    Pending --> Running : 调度执行
    Pending --> Cancelled : 用户取消

    Running --> Paused : 用户暂停
    Running --> AwaitingApproval : 需要审批
    Running --> AwaitingInput : 需要输入
    Running --> RateLimited : 被限流
    Running --> Completed : 执行成功
    Running --> Failed : 执行失败

    Paused --> Running : 恢复执行
    Paused --> Cancelled : 用户取消

    AwaitingApproval --> Running : 审批通过
    AwaitingApproval --> Cancelled : 用户取消

    AwaitingInput --> Running : 提供输入
    AwaitingInput --> Cancelled : 用户取消

    RateLimited --> Running : 限流解除

    Failed --> Running : 重试（新 Run）
    Failed --> [*] : 放弃

    Completed --> [*]
    Cancelled --> [*]
```

### 4.2 Run 状态机

```mermaid
stateDiagram-v2
    [*] --> Starting : 分配运行时

    Starting --> Running : 运行时就绪
    Starting --> Failed : 分配失败

    Running --> Paused : 暂停（保存 checkpoint）
    Running --> AwaitingApproval : 请求审批
    Running --> AwaitingInput : 请求输入
    Running --> RateLimited : 被限流
    Running --> Completed : 正常结束
    Running --> Failed : 崩溃/错误

    Paused --> Running : 恢复
    AwaitingApproval --> Running : 审批结果
    AwaitingInput --> Running : 输入结果
    RateLimited --> Running : 冷却结束

    Completed --> [*]
    Failed --> [*]
```

### 4.3 状态转换规则

```rust
// crates/task-center/src/state_machine.rs

impl TaskStatus {
    /// 检查状态转换是否合法。编译期不能保证全部约束，
    /// 但运行时检查可以拦截非法转换。
    pub fn can_transition_to(self, target: TaskStatus) -> bool {
        use TaskStatus::*;
        matches!(
            (self, target),
            // Pending 可以开始或取消
            (Pending, Running) |
            (Pending, Cancelled) |
            // Running 可以暂停、等待、完成、失败
            (Running, Paused) |
            (Running, AwaitingApproval) |
            (Running, AwaitingInput) |
            (Running, RateLimited) |
            (Running, Completed) |
            (Running, Failed) |
            // 暂停可以恢复或取消
            (Paused, Running) |
            (Paused, Cancelled) |
            // 等待状态可以恢复或取消
            (AwaitingApproval, Running) |
            (AwaitingApproval, Cancelled) |
            (AwaitingInput, Running) |
            (AwaitingInput, Cancelled) |
            // 限流可以恢复
            (RateLimited, Running) |
            // 失败可以重试
            (Failed, Running)
        )
    }
}
```

## 5. SQLite Schema

```sql
-- 任务表
CREATE TABLE IF NOT EXISTS tasks (
    id              TEXT PRIMARY KEY,
    goal            TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'pending'
                    CHECK (status IN (
                        'pending', 'running', 'paused',
                        'awaiting-approval', 'awaiting-input',
                        'completed', 'failed', 'cancelled', 'rate-limited')),
    priority        TEXT NOT NULL DEFAULT 'normal'
                    CHECK (priority IN ('low', 'normal', 'high')),
    source_session_id TEXT,
    required_capabilities TEXT NOT NULL DEFAULT '[]',
    tags            TEXT NOT NULL DEFAULT '[]',
    max_retries     INTEGER NOT NULL DEFAULT 3,
    retry_count     INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at      INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
CREATE INDEX IF NOT EXISTS idx_tasks_created ON tasks(created_at DESC);

-- 执行表
CREATE TABLE IF NOT EXISTS runs (
    id              TEXT PRIMARY KEY,
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    attempt         INTEGER NOT NULL DEFAULT 1,
    session_id      TEXT,
    status          TEXT NOT NULL DEFAULT 'starting'
                    CHECK (status IN (
                        'starting', 'running', 'paused',
                        'awaiting-approval', 'awaiting-input',
                        'rate-limited', 'completed', 'failed', 'cancelled')),
    outcome         TEXT CHECK (outcome IS NULL OR outcome IN (
                        'success', 'crashed', 'timed-out',
                        'cancelled', 'rate-limited', 'error')),
    generation      INTEGER NOT NULL DEFAULT 0,
    model           TEXT,
    agent           TEXT,
    started_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    ended_at        INTEGER
);

CREATE INDEX IF NOT EXISTS idx_runs_task ON runs(task_id, attempt DESC);

-- 步骤表
CREATE TABLE IF NOT EXISTS steps (
    id              TEXT PRIMARY KEY,
    run_id          TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    sequence        INTEGER NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    status          TEXT NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending', 'running', 'completed', 'failed', 'skipped')),
    input           TEXT,
    output          TEXT,
    started_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    ended_at        INTEGER
);

CREATE INDEX IF NOT EXISTS idx_steps_run ON steps(run_id, sequence);

-- 事件表（append-only）
CREATE TABLE IF NOT EXISTS task_events (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    run_id          TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    timestamp       INTEGER NOT NULL DEFAULT (unixepoch()),
    -- JSON 序列化的 TaskEventKind
    kind            TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_task_events_task
    ON task_events(task_id, timestamp);
CREATE INDEX IF NOT EXISTS idx_task_events_run
    ON task_events(run_id, timestamp);

-- 检查点表
CREATE TABLE IF NOT EXISTS checkpoints (
    id              TEXT PRIMARY KEY,
    run_id          TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    saved_at        INTEGER NOT NULL DEFAULT (unixepoch()),
    -- 二进制状态快照
    state_blob      BLOB NOT NULL,
    last_event_id   INTEGER NOT NULL,
    source          TEXT NOT NULL DEFAULT 'user-pause'
                    CHECK (source IN (
                        'user-pause', 'app-shutdown', 'periodic', 'step-boundary'))
);

CREATE INDEX IF NOT EXISTS idx_checkpoints_run
    ON checkpoints(run_id, saved_at DESC);
```

## 6. TaskCenter API

```rust
// crates/task-center/src/lib.rs

pub struct TaskCenter {
    db: rusqlite::Connection,
    /// 活跃的运行时句柄。TaskCenter 不拥有运行时——
    /// 它通过 RuntimeHandle 与 supervisor 交互。
    runtime_handle: Box<dyn RuntimeHandle>,
}

/// TaskCenter 与运行时交互的接口。
/// 实现在 apps/desktop/src-tauri/ 中，桥接到 supervisor + RuntimeAdapter。
pub trait RuntimeHandle: Send + Sync {
    /// 为任务分配一个运行时 session。返回 session ID。
    fn allocate_session(&self, task_id: &str, cwd: &Path)
        -> Result<String, RuntimeError>;

    /// 向运行时提交 prompt。
    fn submit_prompt(&self, session_id: &str, text: &str, images: &[ImageRef])
        -> Result<(), RuntimeError>;

    /// 暂停运行时（保存 checkpoint）。
    fn pause(&self, session_id: &str) -> Result<Vec<u8>, RuntimeError>;

    /// 从 checkpoint 恢复运行时。
    fn resume(&self, session_id: &str, checkpoint: &[u8])
        -> Result<(), RuntimeError>;

    /// 终止运行时。
    fn shutdown(&self, session_id: &str) -> Result<(), RuntimeError>;

    /// 订阅运行时事件流。返回的 Receiver 在运行时结束时关闭。
    fn subscribe_events(&self, session_id: &str)
        -> Option<std::sync::mpsc::Receiver<RuntimeEvent>>;
}

impl TaskCenter {
    pub fn open(db_path: &Path, runtime_handle: Box<dyn RuntimeHandle>)
        -> Result<Self, TaskError>;

    // ── 任务生命周期 ──

    /// 创建新任务。
    pub fn create_task(&self, goal: String, options: TaskOptions)
        -> Result<Task, TaskError>;

    /// 开始执行任务（分配运行时，创建 Run）。
    pub fn start_task(&self, task_id: &str) -> Result<Run, TaskError>;

    /// 暂停任务。保存 checkpoint。
    pub fn pause_task(&self, task_id: &str, reason: &str)
        -> Result<Checkpoint, TaskError>;

    /// 恢复任务。从最近的 checkpoint 继续。
    pub fn resume_task(&self, task_id: &str) -> Result<(), TaskError>;

    /// 取消任务。
    pub fn cancel_task(&self, task_id: &str, reason: Option<&str>)
        -> Result<(), TaskError>;

    /// 重试失败的任务。创建新的 Run。
    pub fn retry_task(&self, task_id: &str) -> Result<Run, TaskError>;

    // ── 查询 ──

    /// 列出任务，支持按状态/标签/时间过滤。
    pub fn list_tasks(&self, filter: TaskFilter) -> Result<Vec<TaskSummary>, TaskError>;

    /// 获取任务详情（含 Run 列表）。
    pub fn get_task(&self, task_id: &str) -> Result<Option<TaskDetail>, TaskError>;

    /// 获取任务的事件流。
    pub fn get_events(&self, task_id: &str, after_event_id: Option<i64>)
        -> Result<Vec<TaskEvent>, TaskError>;

    /// 获取任务的最新 checkpoint。
    pub fn get_latest_checkpoint(&self, task_id: &str)
        -> Result<Option<Checkpoint>, TaskError>;

    // ── 事件处理 ──

    /// 处理来自运行时的 RuntimeEvent。
    /// 由事件泵调用，将 RuntimeEvent 映射为 TaskEvent 并追加。
    pub fn handle_runtime_event(&self, session_id: &str, event: &RuntimeEvent)
        -> Result<(), TaskError>;

    // ── 应用生命周期 ──

    /// 应用关闭前保存所有活跃任务的状态。
    pub fn shutdown(&self) -> Result<ShutdownReport, TaskError>;

    /// 应用启动时恢复之前的活跃任务。
    pub fn restore(&self) -> Result<RestoreReport, TaskError>;
}
```

## 7. Crate 结构

新增 `crates/task-center/` crate：

```
crates/task-center/
├── Cargo.toml          # 依赖：rusqlite, serde, serde_json, thiserror, uuid
├── src/
│   ├── lib.rs          # TaskCenter struct + 公共 API
│   ├── types.rs        # Task, Run, Step, TaskEvent, Checkpoint 等
│   ├── schema.rs       # SQLite schema 迁移
│   ├── state_machine.rs # 状态转换验证
│   ├── scheduler.rs    # 任务调度（Phase 2：优先级队列、并发限制）
│   ├── event_mapper.rs # RuntimeEvent → TaskEvent 映射
│   ├── checkpoint.rs   # Checkpoint 序列化/反序列化
│   ├── recovery.rs     # 应用启动恢复逻辑
│   └── error.rs        # TaskError
```

依赖方向：

```
apps/desktop/src-tauri → crates/task-center
crates/task-center → (无 minds 内部依赖，仅 rusqlite + serde)
crates/task-center 定义 RuntimeHandle trait
apps/desktop/src-tauri 提供 RuntimeHandle 实现（桥接到 supervisor）
```

## 8. 与现有系统的集成

### 8.1 与 Supervisor 的关系

```
┌─────────────────────────────────────────────────────────────┐
│ apps/desktop/src-tauri                                       │
│                                                              │
│  ┌──────────────┐     ┌──────────────────┐                  │
│  │ TaskCenter   │────▶│ RuntimeHandle    │                  │
│  │ (任务编排)    │     │ (trait 实现)      │                  │
│  └──────────────┘     └────────┬─────────┘                  │
│                                │                             │
│                     ┌──────────▼──────────┐                  │
│                     │ Supervisor          │                  │
│                     │ (进程生命周期)        │                  │
│                     └──────────┬──────────┘                  │
│                                │                             │
│                     ┌──────────▼──────────┐                  │
│                     │ RuntimeAdapter      │                  │
│                     │ (OMP 协议适配)       │                  │
│                     └─────────────────────┘                  │
└─────────────────────────────────────────────────────────────┘
```

- **TaskCenter** 决定"做什么"（任务编排、调度、状态管理）
- **RuntimeHandle** 桥接"怎么做"（将任务操作翻译为 supervisor + adapter 调用）
- **Supervisor** 管理"运行时进程"（spawn、restart、shutdown）
- **RuntimeAdapter** 处理"协议翻译"（HostCommand ↔ OMP wire format）

### 8.2 事件流集成

```rust
// apps/desktop/src-tauri/src/task_bridge.rs（新增）

/// 将 runtime event pump 与 task center 连接。
/// 每个活跃的 Run 有一个对应的事件处理循环。
pub struct TaskBridge {
    task_center: Arc<TaskCenter>,
}

impl TaskBridge {
    /// 为一个 Run 启动事件监听。
    /// 在后台 tokio task 中运行，不阻塞 UI。
    pub fn watch_run(
        &self,
        run: &Run,
        event_rx: mpsc::Receiver<RuntimeEvent>,
    ) -> JoinHandle<()> {
        let tc = self.task_center.clone();
        let run_id = run.id.clone();
        let session_id = run.session_id.clone().unwrap_or_default();

        tokio::spawn(async move {
            while let Ok(event) = event_rx.recv() {
                // 1. 将 RuntimeEvent 映射为 TaskEvent 并持久化
                let _ = tc.handle_runtime_event(&session_id, &event);

                // 2. 同时转发给 UI（通过 Tauri event）
                // 这样 UI 既能看到实时对话，也能看到任务进度
                // ...
            }
        })
    }
}
```

### 8.3 从对话创建任务

```rust
// 用户可以在对话中右键选择一段内容，创建后台任务

#[tauri::command]
pub async fn task_create_from_conversation(
    state: State<'_, TaskCenterState>,
    session_id: String,
    /// 触发任务的上下文（可以是最后一条用户消息、选中的文本等）
    context: String,
    /// 任务目标描述
    goal: String,
) -> Result<Task, TaskRpcError> {
    let task_center = state.inner().0.lock().await;
    task_center.create_task(goal, TaskOptions {
        source_session_id: Some(session_id),
        ..Default::default()
    }).map_err(TaskRpcError::from)
}
```

### 8.4 任务输出回到对话

任务完成后，用户可以选择将结果插入到对话中：

```rust
#[tauri::command]
pub async fn task_inject_result_to_conversation(
    state: State<'_, TaskCenterState>,
    runtime_state: State<'_, RuntimeState>,
    task_id: String,
    target_session_id: String,
) -> Result<(), TaskRpcError> {
    let tc = state.inner().0.lock().await;
    let task = tc.get_task(&task_id)?.ok_or(TaskRpcError::not_found())?;

    // 获取任务的最终输出
    let events = tc.get_events(&task_id, None)?;
    let result = extract_task_result(&events)?;

    // 作为 assistant 消息注入目标会话
    // 通过 RuntimeAdapter 的 submit 接口发送
    // ...
}
```

### 8.5 应用关闭与恢复

```rust
// apps/desktop/src-tauri/src/lib.rs

/// Tauri 的 exit 事件处理
fn on_exit(app: &mut App, exit_code: ExitCode) -> bool {
    let task_center = app.state::<TaskCenterState>();
    // 同步调用——exit handler 不能是 async
    let report = task_center.0.blocking_lock().shutdown();
    // report 记录了哪些任务被保存了 checkpoint
    // 下次启动时 restore() 会读取这些 checkpoint
    true
}

/// 应用启动时的恢复逻辑
async fn on_startup(app: &App) {
    let task_center = app.state::<TaskCenterState>();
    let report = task_center.0.lock().await.restore();
    // report 包含恢复的任务列表
    // UI 可以显示"已恢复 N 个后台任务"的通知
}
```

## 9. UI 设计

### 9.1 任务中心面板

在应用侧边栏新增"任务中心"入口（与对话列表并列）：

```
┌─ 任务中心 ─────────────────────────────────────────────────┐
│                                                            │
│  活跃任务 (3)                                               │
│  ┌──────────────────────────────────────────────────────┐  │
│  │ ● 代码审查 PR #42                    运行中  2m 30s  │  │
│  │   [暂停] [取消]                                       │  │
│  │   ▸ Step 1: 读取 diff ✓                              │  │
│  │   ▸ Step 2: 分析变更 ● 进行中                         │  │
│  │   ▸ Step 3: 生成评论 ○ 待执行                         │  │
│  └──────────────────────────────────────────────────────┘  │
│  ┌──────────────────────────────────────────────────────┐  │
│  │ ● 重构 auth 模块                     等待审批         │  │
│  │   ⚠ 需要确认：是否允许写入 src/auth/？                │  │
│  │   [批准] [拒绝] [查看详情]                             │  │
│  └──────────────────────────────────────────────────────┘  │
│  ┌──────────────────────────────────────────────────────┐  │
│  │ ○ 生成 API 文档                      已暂停          │  │
│  │   已运行 5m · checkpoint 已保存                       │  │
│  │   [恢复] [取消]                                       │  │
│  └──────────────────────────────────────────────────────┘  │
│                                                            │
│  已完成 (12)                          [展开全部]            │
│  ┌──────────────────────────────────────────────────────┐  │
│  │ ✓ 修复 README 拼写错误               完成  10:32     │  │
│  │ ✗ 部署 staging 环境                  失败  09:15     │  │
│  │   [重试] [查看日志]                                    │  │
│  └──────────────────────────────────────────────────────┘  │
│                                                            │
│  [+ 新建任务]                                              │
└────────────────────────────────────────────────────────────┘
```

### 9.2 任务详情视图

点击任务展开详情面板：

```
┌─ 任务详情 ─────────────────────────────────────────────────┐
│ 代码审查 PR #42                                            │
│ 状态：运行中 · 已运行 2m 30s · 模型：claude-sonnet-4-20250514         │
│                                                            │
│ 执行历史                                                    │
│ ┌ Run #1 (当前) ─────────────────────────────────────────┐ │
│ │ Session: abc123 · Generation: 0                         │ │
│ │ Token: 12.3K in / 4.5K out · Cost: $0.08              │ │
│ │                                                         │ │
│ │ 事件时间线                                               │ │
│ │ 14:32:01  ▶ Turn started                               │ │
│ │ 14:32:02  🔧 Tool: read (diff.patch)                   │ │
│ │ 14:32:05  ✓ Tool completed (2.1KB)                     │ │
│ │ 14:32:06  💬 Assistant: "分析变更范围..."                │ │
│ │ 14:32:08  🔧 Tool: bash (cargo test)                   │ │
│ │ 14:32:15  ✓ Tool completed (exit 0)                    │ │
│ │ 14:32:16  💬 Assistant: "发现两个问题..."               │ │
│ │ ...                                                     │ │
│ └─────────────────────────────────────────────────────────┘ │
│                                                            │
│ [查看对话] [暂停] [取消]                                    │
└────────────────────────────────────────────────────────────┘
```

### 9.3 系统托盘集成

后台任务在系统托盘显示状态：

```
[Minds 图标] ── 3 个后台任务运行中
  ├─ ● 代码审查 PR #42 (2m 30s)
  ├─ ⚠ 重构 auth 模块 (等待审批)
  └─ ○ 生成 API 文档 (已暂停)
```

## 10. 调度与并发

### 10.1 调度器（Phase 2）

```rust
// crates/task-center/src/scheduler.rs

pub struct Scheduler {
    /// 最大并发运行数（受限于系统资源和 API 限流）
    max_concurrent: usize,
    /// 当前活跃运行数
    active_count: usize,
}

impl Scheduler {
    /// 选择下一个待执行的任务。
    /// 优先级：High > Normal > Low，同优先级按创建时间 FIFO。
    pub fn select_next(&self, pending: &[Task]) -> Option<&Task> {
        pending.iter()
            .filter(|t| t.status == TaskStatus::Pending)
            .max_by(|a, b| {
                a.priority.cmp(&b.priority)
                    .then(a.created_at.cmp(&b.created_at))
            })
    }

    /// 是否还有空间启动新任务。
    pub fn has_capacity(&self) -> bool {
        self.active_count < self.max_concurrent
    }
}
```

### 10.2 限流处理

当运行时报告 rate limit 时：

```rust
impl TaskCenter {
    fn handle_rate_limit(&self, run: &Run, retry_after_ms: u64) -> Result<(), TaskError> {
        // 1. 更新 Run 状态为 RateLimited
        self.update_run_status(&run.id, RunStatus::RateLimited)?;
        // 2. 更新 Task 状态
        self.update_task_status(&run.task_id, TaskStatus::RateLimited)?;
        // 3. 记录事件
        self.append_event(&run.task_id, &run.id, TaskEventKind::RateLimited {
            retry_after_ms,
        })?;
        // 4. 调度恢复（Phase 2：用 tokio timer）
        // scheduler.schedule_wake(&run.task_id, Duration::from_millis(retry_after_ms));
        Ok(())
    }
}
```

## 11. 迁移路径

### Phase 1：后台 Prompt 执行

**目标：** 支持"发送 prompt 后关闭窗口，任务在后台继续运行"。

1. 新增 `crates/task-center/` crate，含 schema 建表
2. 实现 `TaskCenter::create_task` / `start_task` / `cancel_task`
3. 实现 `RuntimeHandle` trait（在 `apps/desktop/src-tauri/` 中）
4. 实现 `event_mapper`：RuntimeEvent → TaskEvent
5. 实现 `shutdown` / `restore`（应用关闭时保存状态，启动时恢复）
6. 新增 Tauri 命令：`task_create` / `task_list` / `task_cancel`
7. UI 新增任务中心面板（列表 + 简单进度显示）

**验证标准：** 用户可以创建一个后台任务，关闭对话窗口，任务继续运行，完成后在任务中心查看结果。

### Phase 2：暂停/恢复 + 审批

**目标：** 支持暂停/恢复，以及审批请求的后台处理。

1. 实现 `pause_task` / `resume_task`（含 checkpoint 序列化）
2. 实现 `handle_runtime_event` 中的审批映射
3. UI 增加暂停/恢复按钮、审批通知
4. 实现 scheduler（优先级队列、并发限制）
5. 实现限流自动恢复

**验证标准：** 用户可以暂停一个运行中的任务，关闭应用，重新打开后恢复任务继续执行。

### Phase 3：多步骤工作流

**目标：** 支持定义多步骤任务（类似 Recipe）。

1. 扩展 Step 模型，支持步骤定义和执行
2. 实现步骤间的状态传递
3. 实现 step boundary checkpoint
4. UI 增加步骤进度显示

## 12. 与 Capability Registry 的关系

Task Center 与 Capability Registry 是正交的两个系统：

|          | Capability Registry      | Task Center                 |
| -------- | ------------------------ | --------------------------- |
| 管理什么 | 能力（工具、服务、配置） | 执行（任务、运行、步骤）    |
| 核心操作 | 安装/启用/禁用/更新      | 创建/执行/暂停/恢复         |
| 生命周期 | 长期存在，跨会话         | 有明确的开始和结束          |
| 持久化   | 能力元数据 + 状态        | 任务 + 运行 + 事件 + 检查点 |

两者的交叉点：

- 创建任务时可以声明 `required_capabilities`（需要哪些 MCP Server / Agent）
- TaskCenter 在启动前可以通过 Registry 检查依赖是否满足
- 任务的执行统计可以回写到 Registry（某个 MCP Server 被多少任务使用了）

## 13. 开放问题

1. **Checkpoint 格式：** OMP 运行时是否支持 checkpoint？如果不支持，Phase 2 的暂停/恢复只能通过重放对话历史实现（从 SQLite 的 session 文件恢复对话上下文，然后继续）。需要研究 OMP 的 session 文件格式是否支持这种操作。

2. **并发运行时：** 当前 supervisor 模型是一个 session 一个运行时进程。多任务并发意味着多个运行时进程同时运行。需要确认 OMP 是否支持多进程并发（进程池、资源隔离）。

3. **任务输出存储：** 大型任务的输出（如代码生成）可能很大。是存在 TaskEvent 的 `output` 字段中，还是存文件引用？建议超过 1MB 的输出存文件，TaskEvent 只存路径。

4. **任务间通信：** 一个任务能否依赖另一个任务的输出？Phase 1/2 不支持。Phase 3 可以通过"任务输出 → 下一个任务输入"的管道实现。

5. **与现有 supervisor 的冲突：** 如果用户在对话中使用运行时，同时后台任务也使用运行时，两者是否冲突？需要确认 OMP 是否支持多 session 并发。如果不支持，后台任务需要排队等待前台对话空闲。

6. **数据库共享：** Capability Registry（文档 17）和 Task Center 都使用 SQLite。建议使用同一个数据库文件（`<app_data_dir>/minds.db`），但两个 crate 各自管理自己的表。需要确保 SQLite 连接是同一个（或通过 WAL 模式支持多连接）。
