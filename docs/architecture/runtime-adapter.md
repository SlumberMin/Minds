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

### 3.4 监督器 `crates/runtime`

与具体 Runtime 无关，移植 omp GUI `sidecar.ts` / `sidecar-pool.ts` 中经实战验证的行为：

- 崩溃循环保护：带指数退避的重启，连续失败后停止并上报；
- generation 计数：丢弃上一代进程迟到的 `ready`；
- 会话槽位表：同一会话只允许一个持有者；
- 预热进程：备用进程通过切换会话直接接管（Phase 2 起）；
- 事件泵：16 ms 合批后发给前端。

## 4. TS 侧

### 4.1 `packages/runtime-contract`（Phase 1 创建）

与 Rust 领域类型一一对应的 TS 类型，以及 `RuntimePort` 接口。类型映射保持手工同步，并用一个双向契约测试锁定（同一份 JSON 样例在 Rust 侧序列化、在 TS 侧解析，反之亦然）。

```ts
export interface RuntimePort {
	listRuntimes(): Promise<RuntimeDescriptor[]>;
	open(session: SessionRef, runtimeId: string): Promise<RuntimeHandle>;
}

export interface RuntimeHandle {
	descriptor: RuntimeDescriptor;
	submit(command: HostCommand): Promise<void>;
	events(): AsyncIterable<RuntimeEvent>;
	close(): Promise<void>;
}
```

### 4.2 渲染层的使用方式

- store 只依赖 `RuntimePort`，不依赖 Tauri API；
- 测试与设计稿用内存版 `RuntimePort` 替代，等价于 omp GUI 的合成 sidecar fixture；
- 任何组件出现 OMP 专有名词（如 `extension_ui_request`、`prompt_result`）即为违规。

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

| 问题                  | 选项                        | 倾向                                   |
| --------------------- | --------------------------- | -------------------------------------- |
| Runtime 获取          | 系统检测 / 托管下载 / 内嵌  | 见 ADR-0004                            |
| 第二个 Runtime 的时机 | 先做抽象不实现 / 等需求出现 | 先按抽象写，但不预先实现任何第二适配器 |
