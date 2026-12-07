# Runtime Adapter 设计

> 状态：设计草案，Phase 1 落地时修订。代码片段为示意，不是最终签名。

## 1. 目标

1. 渲染层与共享包对 OMP **零感知**；
2. 接入第二个 Runtime（自定义 Harness、第三方）时只新增一个适配器；
3. 不同 Runtime 共享桌面 UI、模型配置、工作区与部分工具管理；
4. 把 OMP 的弱契约（文本审批、私有文件格式）关在适配器内部。

## 2. 分层

```
渲染层  ──依赖──▶  RuntimePort（TS 接口）
                        │  类型化命令 / 事件
                 Tauri IPC（bridge/）
                        │
                 crates/runtime  ──▶  trait RuntimeAdapter
                        │                      ▲
                        │          ┌───────────┴───────────┐
                 OmpRuntimeAdapter            CustomRuntimeAdapter …
                 crates/runtime-omp            （未来）
                        │
                 crates/vendor/omp-rpc ──▶ omp --mode rpc-ui
```

## 3. Rust 侧

### 3.1 领域类型（Rust 为事实来源）

```rust
pub enum RuntimeKind { Omp, Custom, ThirdParty }

pub struct RuntimeDescriptor {
    pub id: String,
    pub kind: RuntimeKind,
    pub version: Option<Semver>,
    pub source: RuntimeSource,      // System | Managed | Bundled
    pub capabilities: Capabilities, // 由 ready 帧与探针得出，不靠版本号硬判断
}

/// Minds 自有的宿主命令。与任何 Runtime 的 wire 格式无关。
pub enum HostCommand {
    Prompt { text: String, images: Vec<ImageRef> },
    Steer { text: String },
    Abort,
    AnswerUi { request_id: UiRequestId, answer: UiAnswer },
    SwitchModel { provider: String, model_id: String },
    // …
}

/// Minds 自有的事件。已分类、已归一。
pub enum RuntimeEvent {
    Bound { session: SessionRef },
    TurnStarted,
    MessageUpdated { message_id: MessageId, patch: MessagePatch },
    ToolCall(ToolCallEvent),        // Started / Updated / Finished
    UiRequested(UiRequest),         // Approval / Confirm / Input / Editor / Ask / Form
    TurnYielded { status: TurnStatus },
    SessionSettled,
    Subagent(SubagentEvent),
    Notice(Notice),
    Stopped { reason: StopReason },
}

pub trait RuntimeAdapter: Send {
    fn descriptor(&self) -> &RuntimeDescriptor;
    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError>;
    fn subscribe(&self) -> Receiver<RuntimeEvent>;
    fn shutdown(&self, mode: ShutdownMode) -> Result<(), RuntimeError>;
}
```

### 3.2 OMP 适配器 `crates/runtime-omp`

职责边界：

| 职责        | 做法                                                                                                       |
| ----------- | ---------------------------------------------------------------------------------------------------------- |
| 启动        | `omp --mode rpc-ui`，代码控制参数与用户参数分离，用户参数经拒绝名单过滤（移植 omp GUI 的做法）             |
| 传输        | 完全交给 vendored 的官方 `omp-rpc` 客户端（v2 协商、分片重组、按 id 关联）                                 |
| 线程        | 官方客户端是阻塞式：每个会话独占一个线程，事件经 channel 送入 Tauri 的 async 世界                          |
| 事件归一    | `message_update` → `MessageUpdated`；`prompt_result` → `TurnYielded`；`session_settled` → `SessionSettled` |
| 降流量      | 握手后立即 `set_event_filter { messageUpdates: "delta" }`                                                  |
| UI 请求分类 | 见 §3.3                                                                                                    |
| 未识别请求  | 一律回 cancel 并上报诊断，**绝不悬挂**                                                                     |
| 并存        | 切换会话前查询 `get_session_lease`                                                                         |

### 3.3 UI 请求分类（风险 R2 的落点）

适配器里只有一个模块知道"审批长什么样"：

```
extension_ui_request
  ├─ method = form                       → Form
  ├─ method = ask                        → Ask
  ├─ method = select
  │    ├─ 标题首行以 "Allow tool: " 起头  → Approval { tool, details, choices }
  │    └─ 其他                            → Select
  ├─ method = confirm / input / editor   → 对应类型
  └─ 其他 / 未知 method                  → Cancel + 诊断上报
```

**二次关联**：被识别为 Approval 的请求，其工具名要与当前挂起的工具调用（助手消息里尚未开始的 tool call）匹配。匹配成功则把工具参数一并带上，供 UI 渲染命令、路径、diff 预览；匹配失败按"未知询问"兜底展示。

**结构化输出与置信度**（2026-12-07 补充，吸收 [07](../research/07-mechanisms-to-adopt.md) E6）：分类结果不是一个裸枚举，而是带证据的结构：

```rust
pub struct ApprovalRequest {
    pub tool: String,
    pub call: Option<ToolCallRef>,       // 二次关联成功时有值
    pub paths: Vec<PathAccess>,          // 从参数里抽出的读 / 写路径清单（Codex 做法）
    pub choices: Vec<ApprovalChoice>,    // 原样保留 Runtime 给的选项
    pub confidence: Confidence,          // Exact（前缀 + 关联都命中）| Partial（只命中前缀）
}
```

`Partial` 时 UI 不隐藏任何原文：标题、选项按 Runtime 原文完整展示，并标注"未能确认是哪个工具调用"。这让上游改字时的退化是可见的，而不是静默失效。

### 3.4 监督器 `crates/runtime`

与具体 Runtime 无关，移植 omp GUI `sidecar.ts` / `sidecar-pool.ts` 中经实战验证的行为：

- 崩溃循环保护：带指数退避的重启，连续失败后停止并上报；
- generation 计数：丢弃上一代进程迟到的 `ready`；
- 会话槽位表：同一会话只允许一个持有者；
- 预热进程：备用进程通过切换会话直接接管（Phase 2 起）；
- 事件泵：16 ms 合批后发给前端，带背压（§3.5）。

### 3.5 事件泵背压

前端渲染跟不上时（主线程卡顿、窗口最小化），事件不能无限堆积，也不能随意丢弃：

1. **可合并事件**（`MessageUpdated` 的文本增量、工具输出增量）：同一 `message_id` 在队列里的多个增量就地拼接成一个，队列长度不随 token 数增长；
2. **不可合并事件**（`UiRequested`、`TurnYielded`、`SessionSettled`、`Stopped`）：永不丢弃、永不合并，保持相对顺序；
3. 前端每处理完一批回一个 ack；未 ack 的批次超过 2 个时，泵把合批间隔从 16 ms 逐步放宽到 100 ms，ack 恢复后再收紧；
4. 窗口隐藏时只合并不发送，显示时一次性补发。

### 3.6 合成适配器与事件剧本

`crates/runtime-synthetic` 实现同一个 `RuntimeAdapter` trait，数据来自**事件剧本**：一个 JSON 文件，按时间顺序列出"等待宿主命令 / 延迟 N ms / 发出领域事件 / 注入故障"四类步骤。

- 剧本只包含 Minds 领域事件，不含任何 OMP wire 格式，因此可以放在 `packages/runtime-contract/fixtures/` 供 TS 测试共用；
- 线 B 的录制器把真实会话归一后的事件写成剧本，真实行为由此进入回归测试；
- 契约测试：同一组宿主命令分别喂给合成适配器（回放剧本）与真实适配器，比较领域事件序列（忽略时间戳与 id 的具体取值）。

## 4. TS 侧

### 4.1 `packages/runtime-contract`（Phase 1 线 A 已创建）

与 Rust 领域类型一一对应的 TS 类型，以及 `RuntimePort` 接口。类型映射手工同步，用一份共享 fixture 双向锁定：`crates/runtime/tests/fixtures.rs` 把 `packages/runtime-contract/fixtures/*.json` 反序列化再序列化，逐字段比对。

```ts
export interface RuntimePort {
	listRuntimes(): Promise<RuntimeDescriptor[]>;
	open(session: SessionRef, runtimeId: string): Promise<RuntimeHandle>;
}

export interface RuntimeHandle {
	readonly descriptor: RuntimeDescriptor;
	submit(command: HostCommand): Promise<void>;
	/** 批次投递；消费者渲染后 ack，未 ack 的批次数就是背压信号 */
	events(signal?: AbortSignal): AsyncIterable<RuntimeBatch>;
	ack(seq: number): Promise<void>;
	close(): Promise<void>;
}
```

模块划分（全部零依赖、手写校验）：

| 文件                                    | 内容                                                |
| --------------------------------------- | --------------------------------------------------- |
| `src/domain.ts`                         | 领域类型与 `RuntimeBatch`                           |
| `src/validate-primitives.ts`            | `ContractViolation` 与基础断言                      |
| `src/validate-runtime.ts`               | `RuntimeDescriptor` / `Capabilities` / `SessionRef` |
| `src/validate-interaction.ts`           | `UiRequest` / `UiAnswer` / `HostCommand`            |
| `src/validate-event.ts`                 | `RuntimeEvent`                                      |
| `src/script.ts` / `src/script-parse.ts` | 事件剧本格式与校验                                  |
| `src/replay.ts`                         | 内存版 `RuntimePort`（浏览器预览与测试）            |
| `src/normalize.ts`                      | 契约比较用的归一化                                  |

### 4.2 渲染层的使用方式

- store 只依赖 `RuntimePort`，不依赖 Tauri API；`bridge/runtime-port.ts` 是唯一 import `@tauri-apps/api` 的模块；
- 浏览器预览（`bun run dev:web`）使用内存版 `RuntimePort`，回放与 Rust 合成适配器同一份事件剧本（§3.6）；
- 任何组件出现 OMP 专有名词（如 `extension_ui_request`、`prompt_result`）即为违规。

### 4.3 Rust 侧落地状态（2026-12-07）

| 模块                               | 内容                                                       |
| ---------------------------------- | ---------------------------------------------------------- |
| `crates/runtime/src/adapter.rs`    | `RuntimeAdapter` trait                                     |
| `crates/runtime/src/supervisor.rs` | 崩溃退避状态机、generation、槽位释放（纯状态机，不起进程） |
| `crates/runtime/src/pump.rs`       | 合批 + 背压 + 暂停                                         |
| `crates/runtime/src/slots.rs`      | 会话槽位表                                                 |
| `crates/runtime-synthetic/`        | 剧本回放适配器；`Clock::Real` 演示 / `Clock::Instant` 测试 |
| `src-tauri/src/session.rs`         | 每会话一线程：适配器 + 泵 + 控制通道（命令 / ack / 停止）  |

**已接线**（2026-12-07，随线 B 一起落地）：`Supervisor` 由 `session.rs` 的 `pump_loop` 驱动，三条都实现了：

1. 槽位在 `open` 时 `claim`，`process_ready` 之后才继续；
2. 事件流结束后调 `process_exited(uptime)`，按 `RestartAfter` / `GiveUp` 重启或让 UI 手动重试，并发出 `runtime.restart` / `runtime.restart-failed` 通知；
3. 重启时用工厂新建适配器；generation 递增，旧句柄的迟到帧按 `GenerationCounter::accepts` 丢弃。

会话槽位只有一套：`SessionManager` 持有 `SlotError::Occupied` 作为"已开"的唯一判据，监督器不另记一份。

**预启动进程**：窗口创建后在后台起一个**不带 session** 的适配器，首次 `open_session` 直接取用，再用 `HostCommand::SwitchSession` 指到目标会话。冷启动到 `ready` 约 1.1 s，而已运行进程切会话只要 0.25 s。取用一次后池子清空 —— 为没人要的进程占内存，换的是用户可能永远不会付的延迟。

## 5. 能力协商

- 不用版本号判断特性；以 `ready` 帧的能力位与运行时探测结果为准。
- 适配器把 Runtime 的能力归一为 `Capabilities`，UI 据此显示或隐藏功能。
- 未知事件、未知字段、未知命令响应一律容忍并记录。

## 6. 多 Runtime 的共享面

| 能力     | 共享方式                                                                                                      |
| -------- | ------------------------------------------------------------------------------------------------------------- |
| 模型配置 | 若 Runtime 支持 Provider 概念，经适配器暴露为统一的模型列表 / 切换命令；不支持则该 Runtime 的模型配置面板降级 |
| 工作区   | 完全共享（属于 Minds，不属于 Runtime）                                                                        |
| 工具权限 | 适配器把各 Runtime 的权限模型归一为 `Approval` 交互；策略配置仍由各 Runtime 自己的配置承载                    |
| 会话历史 | 经适配器归一；无列表能力的 Runtime 只显示 Minds 自己打开过的会话                                              |

## 7. 待决问题

| 问题                  | 选项                        | 倾向                                          |
| --------------------- | --------------------------- | --------------------------------------------- |
| Runtime 获取          | 系统检测 / 托管下载 / 内嵌  | 系统检测 + 托管下载，不内嵌；见 ADR-0004 修订 |
| 第二个 Runtime 的时机 | 先做抽象不实现 / 等需求出现 | 先按抽象写，但不预先实现任何第二适配器        |
