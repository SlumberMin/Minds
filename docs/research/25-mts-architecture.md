# MTS — Minds Tool System 架构设计

> 状态：P0-P5 + 全链路接线完成  
> 日期：2026-12-11  
> 依据：六位开源项目研究 + Minds 现有代码审计

---

## 实施进度

| 阶段 | 内容                                            | 状态    |
| ---- | ----------------------------------------------- | ------- |
| P0   | 核心基础设施（tool-system crate）               | ✅ 完成 |
| P0+  | 现有 host-tools 迁移到 MTS                      | ✅ 完成 |
| P1   | 首批工具（developer + desktop）                 | ✅ 完成 |
| P2   | 桌面自动化（UIA）                               | ✅ 完成 |
| P3   | 端到端集成验证                                  | ✅ 完成 |
| P4+  | 截图与输入工具                                  | ✅ 完成 |
| P5   | 扩展生态（Script/MCP/Recipe/Pack）              | ✅ 完成 |
| P6   | 真实数据接线（Tauri state/MCP client/前端加载） | ✅ 完成 |
| P7   | 执行UI/审计落库/MCP发现/权限控制/配方运行       | ✅ 完成 |
| P8   | 搜索/配方页/工具包/产物/分析/命令面板集成       | ✅ 完成 |
| P9   | 热重载/沙箱/测试/文档/导出/市场/性能/依赖图     | ✅ 完成 |
| P10  | 版本管理/追踪/管道/健康/安全/测试框架           | ✅ 完成 |

### 已实现工具清单

**tool-developer（跨平台，9 个工具）**

| 工具           | 功能                               | 权限        |
| -------------- | ---------------------------------- | ----------- |
| `git_status`   | 显示工作树状态                     | ReadOnly    |
| `git_diff`     | 显示变更差异                       | ReadOnly    |
| `find_files`   | 按文件名模式搜索                   | ReadOnly    |
| `search_code`  | 正则搜索文件内容                   | ReadOnly    |
| `file_info`    | 文件元信息 + SHA-256               | ReadOnly    |
| `image_info`   | 图片尺寸/格式                      | ReadOnly    |
| `image_resize` | 调整图片尺寸                       | Destructive |
| `run_tests`    | 运行测试（cargo/npm/bun/pytest）   | ReadOnly    |
| `check_types`  | 类型检查（cargo/tsc/mypy/pyright） | ReadOnly    |

**tool-desktop（Windows，14 个工具）**

| 工具                | 功能               | 权限        |
| ------------------- | ------------------ | ----------- |
| `list_windows`      | 列出可见窗口       | ReadOnly    |
| `get_active_window` | 获取前台窗口       | ReadOnly    |
| `get_display_info`  | 获取显示器信息     | ReadOnly    |
| `system_info`       | 系统信息           | ReadOnly    |
| `memory_usage`      | 内存使用情况       | ReadOnly    |
| `list_processes`    | 进程列表           | ReadOnly    |
| `ui_tree`           | 获取 UI 元素树     | ReadOnly    |
| `ui_find`           | 按名称/ID 查找元素 | ReadOnly    |
| `ui_click`          | 点击/调用元素      | Destructive |
| `ui_type`           | 输入文本到元素     | Destructive |
| `ui_get_value`      | 获取元素值/文本    | ReadOnly    |
| `screenshot`        | 截取全屏           | ReadOnly    |
| `capture_window`    | 截取指定窗口       | ReadOnly    |
| `capture_region`    | 截取指定区域       | ReadOnly    |
| `key_press`         | 模拟按键           | Destructive |
| `mouse_click`       | 模拟鼠标点击       | Destructive |
| `mouse_move`        | 移动鼠标           | Destructive |

**host-tools（跨平台，3 个工具）**

| 工具            | 功能                  | 权限        |
| --------------- | --------------------- | ----------- |
| `web_fetch`     | 获取网页内容          | ReadOnly    |
| `web_search`    | 网页搜索              | ReadOnly    |
| `notebook_edit` | 编辑 Jupyter Notebook | Destructive |

**总计：23 个工具，70 个测试全部通过**

---

## 一、研究总结

### 1.1 参考项目关键发现

| 项目                   | 核心模式                                                                                                                                                                                                                                                                                        | 对 MTS 的价值                                   |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| **Zed**                | 编译期 `tools!` 宏注册；`AgentTool` trait 强类型 Input/Output；`Result<Output, Output>` 让错误也成为模型可读的结构化输出；分层权限（硬编码 > deny > confirm > allow > 默认）；Shell 命令解析器检测管道链                                                                                        | trait 定义 + 编译期注册 + 分层权限              |
| **Goose**              | MCP-first 扩展模型（一切皆 MCP Server）；Recipe（YAML 打包指令+工具+参数+重试）；Skill（SKILL.md）；三种权限模式（自主/手动/智能）；<25 工具预算                                                                                                                                                | MCP 扩展 + Recipe/Skill 高层抽象 + 工具预算意识 |
| **OpenHands**          | 工具定义与执行器分离；多仓库架构（SDK / UI / Extensions）；事件记录与执行环境隔离                                                                                                                                                                                                               | 定义/执行分离的参考                             |
| **Windows MCP Server** | STA 线程单例（`Desktop.Do()` 序列化所有 COM/UIA 操作）；中间件链（inject-deps → cache-hints → audit → telemetry → rug-pull → tool-policy）；注解驱动权限（`ReadOnlyHint` 等是执行策略而非文档）；`IsError` 约定（预期失败返回 `isError` 结果，非 nil error 保留给基础设施故障）；哈希链审计日志 | STA 单例 + 中间件链 + 注解即策略 + IsError 约定 |
| **desk-mcp**           | 长驻 PowerShell worker（避免每次 1.5s 启动）；C# UIA 自有 STA 线程（`Slot`/`Pump` 模式）；断路器（90s 超时后冷却）；元素缓存环形缓冲（1000 上限）；紧凑树格式（位置数组代替命名对象，>50% token 节省）；Chrome DevTools Protocol 集成                                                           | 长驻 worker + 断路器 + 紧凑树 + 元素缓存        |
| **OpenClaw**           | 五层工具策略（Profile → Provider → Global → Provider-specific → Sandbox）；工具分组（`group:fs`、`group:runtime`）；Node 伴侣设备模型；Tool Search 渐进发现；Code Mode 编程式工具访问                                                                                                           | 五层策略 + 工具分组 + 渐进发现                  |
| **MCP**                | 三原语（Tools/Resources/Prompts）；JSON-RPC 2.0；能力协商；双重错误模型（协议错误 vs 执行错误）；内容多态（text/image/audio/resource_link）；输出 Schema；订阅式变更通知；渐进发现                                                                                                              | 协议基础 + 三原语 + 双重错误                    |

### 1.2 Minds 现有可复用资产

| 组件                 | 位置                                     | 复用度 | 说明                                       |
| -------------------- | ---------------------------------------- | ------ | ------------------------------------------ |
| HostTool 机制        | `crates/vendor/omp-rpc/src/host_tool.rs` | **高** | 运行时无关，任何 Adapter 都能注册          |
| Host-tools crate     | `crates/host-tools/`                     | **高** | 已有 WebFetch/WebSearch/NotebookEdit 模板  |
| 审批策略引擎         | `crates/runtime/src/approval.rs`         | **高** | 路径规则 + 策略模式 + 审计，完全运行时无关 |
| Agent-Trace          | `crates/agent-trace/`                    | **高** | 已有 Tool/Approval SpanKind，直接对接      |
| Workspace            | `crates/workspace/`                      | **高** | 安全模型（不透明 ID、相对路径、包含检查）  |
| RuntimeAdapter trait | `crates/runtime/src/adapter.rs`          | **高** | MTS 可实现此 trait                         |
| Domain types         | `crates/runtime/src/domain.rs`           | **高** | 已运行时无关                               |
| MCP 配置管理         | `crates/runtime-omp/src/mcp.rs`          | **高** | 自包含，合并语义完整                       |
| Terminal             | `crates/terminal/`                       | **中** | Registry 模式可复用，需增强                |
| Supervisor           | `crates/runtime/src/supervisor.rs`       | **高** | 纯状态机，无 I/O                           |

### 1.3 现有主要限制

1. HostTool 处理器同步（`Fn` 非 `async Fn`），长任务阻塞线程
2. 工具一次性注册（`set_custom_tools`），无动态增删
3. 审批审计仅内存（1024 条），不持久化
4. 审批规则仅路径，无命令模式匹配
5. 无多根工作区
6. MCP 仅配置管理，无运行时生命周期

---

## 二、MTS 总体架构

### 2.1 设计原则

1. **定义与执行分离** — ToolManifest 描述工具是什么，Executor 决定怎么跑
2. **注解即策略** — 从 Windows MCP Server 学习：`readOnlyHint`、`destructiveHint` 等注解直接驱动权限决策，不是装饰文档
3. **宿主即能力层** — 工具在 Rust 宿主执行，React 永远不直接执行系统命令
4. **渐进发现** — 不把所有工具 Schema 塞给模型；按任务搜索、按需加载
5. **复用优先** — 不推翻现有成熟模块（HostTool、审批引擎、Agent-Trace、Workspace）
6. **运行时无关** — 核心 crate 不依赖特定 Runtime，OMP/Codex/Claude Code 都能接入

### 2.2 Crate 分层

```
apps/desktop/src          ← UI（通过 bridge/ 访问宿主）
apps/desktop/src/bridge/  ← Tauri IPC 封装
    ↓
apps/desktop/src-tauri/   ← Tauri 命令（薄适配）
    ↓
crates/tool-system/       ← ★ 新增：MTS 核心（Registry、Executor、Permission、Result）
crates/tool-desktop/      ← ★ 新增：Desktop Tools Pack（截图、窗口、UIA）
crates/tool-developer/    ← ★ 新增：Developer Tools Pack（git、search、build）
crates/tool-media/        ← ★ 新增（P2）：File & Media Tools Pack
crates/tool-system-info/  ← ★ 新增（P2）：System Tools Pack
    ↓
crates/host-tools/        ← 已有：OMP HostTool 桥接（WebFetch 等）
crates/runtime/           ← 已有：RuntimeAdapter trait、审批引擎、Domain types
crates/runtime-omp/       ← 已有：OMP 适配器
crates/workspace/         ← 已有：工作区管理、路径安全
crates/agent-trace/       ← 已有：执行追踪
crates/terminal/          ← 已有：PTY 终端
```

约束：

- `crates/tool-system/` 不依赖 Tauri
- `crates/tool-desktop/` 仅 Windows（`#[cfg(windows)]`）
- OMP wire 类型只出现在 `crates/runtime-omp/` 和 `crates/vendor/`
- `apps/desktop/src` 不直接引用任何 `crates/tool-*`

### 2.3 工具调用全链路

```
用户请求
    ↓
Agent（OMP / 其他 Runtime）
    ↓
┌─────────────────────────────────────────────────┐
│ Tool Discovery                                   │
│ 1. Agent 查询可用工具类别（tool_categories）       │
│ 2. 按任务搜索工具（tool_search）                   │
│ 3. 获取候选工具 Schema（tool_describe）            │
│ 4. 确认权限和 Runtime 能力                        │
└─────────────────────────────────────────────────┘
    ↓
┌─────────────────────────────────────────────────┐
│ Tool Invocation                                  │
│ 5. 权限检查（Tool Permission Manager）            │
│    - 硬编码安全规则 > deny > confirm > allow      │
│    - 注解驱动（readOnlyHint → 自动放行）          │
│ 6. Schema 验证（JSON Schema 2020-12）             │
│ 7. 路由到 Executor                               │
└─────────────────────────────────────────────────┘
    ↓
┌─────────────────────────────────────────────────┐
│ Tool Execution                                   │
│ 8. Native Executor：Rust 原生（截图、文件操作）    │
│ 9. System Executor：Win32 / UIA / PowerShell     │
│ 10. Script Executor：Python / Node.js            │
│ 11. MCP Executor：外部 MCP Server                │
│ 12. HostTool Executor：OMP 回调                  │
└─────────────────────────────────────────────────┘
    ↓
┌─────────────────────────────────────────────────┐
│ Tool Result                                      │
│ 13. 结果标准化（ToolResult）                      │
│ 14. 大内容 → Artifact（文件/图片不塞模型上下文）   │
│ 15. Trace 记录（Agent-Trace SpanKind::Tool）     │
│ 16. 审计日志持久化                                │
└─────────────────────────────────────────────────┘
    ↓
Agent 继续
```

---

## 三、统一工具定义（ToolManifest）

### 3.1 Rust 侧定义

```rust
// crates/tool-system/src/manifest.rs

pub struct ToolManifest {
    pub id: String,                    // "screenshot"、"git_status"
    pub name: String,                  // 人类可读名
    pub description: String,           // 模型理解用途的描述
    pub version: String,               // semver

    pub category: ToolCategory,        // Desktop / Developer / File / System / Browser
    pub pack_id: Option<String>,       // "desktop-tools"、"developer-tools"

    pub input_schema: serde_json::Value,  // JSON Schema
    pub output_schema: Option<serde_json::Value>,

    pub executor: ExecutorRef,
    pub platform: Vec<Platform>,       // ["windows"]、["windows", "linux"]
    pub dependencies: Vec<String>,     // ["ffmpeg"]、["python3"]

    pub annotations: ToolAnnotations,
    pub execution: ExecutionPolicy,
}

pub enum ToolCategory {
    Desktop,
    Developer,
    FileMedia,
    System,
    Browser,
    AudioVideo,
    Embedded,
    Web,
    Notebook,
}

pub enum ExecutorRef {
    Native { function: String },       // Rust 原生
    System { api: String },            // Win32 / UIA
    Script { runtime: ScriptRuntime, entry: String },
    Mcp { server: String, tool: String },
    HostTool,                          // OMP HostTool 回调
}

pub enum ScriptRuntime {
    PowerShell,
    Python,
    NodeJs,
}

pub enum Platform {
    Windows,
    Linux,
    MacOS,
}

/// 注解即策略 — 直接驱动权限决策
pub struct ToolAnnotations {
    pub read_only_hint: bool,          // true → 自动放行
    pub destructive_hint: bool,        // true → 必须确认
    pub open_world_hint: bool,         // true → 网络访问
    pub idempotent_hint: bool,         // true → 可安全重试
    pub requires_screen_capture: bool, // true → 需要截图权限
    pub requires_input_control: bool,  // true → 需要键鼠控制权限
    pub requires_admin: bool,          // true → 需要管理员权限
}

pub struct ExecutionPolicy {
    pub timeout_ms: u64,
    pub cancellable: bool,
    pub max_output_bytes: usize,       // 超出 → Artifact
}
```

### 3.2 与 OMP HostTool 的映射

现有 `HostToolDefinition` 已包含：name、description、parameters（JSON Schema）、label、hidden、load_mode、reads_skill_uris。

MTS 的 `ToolManifest` 通过适配层转换为 `HostToolDefinition`：

```rust
// crates/tool-system/src/omp_bridge.rs

impl ToolManifest {
    pub fn to_host_tool_definition(&self) -> omp_rpc::HostToolDefinition {
        omp_rpc::HostToolDefinition {
            name: self.id.clone(),
            description: self.description.clone(),
            parameters: /* from input_schema */,
            label: Some(self.name.clone()),
            hidden: Some(false),
            load_mode: None,
            reads_skill_uris: Some(false),
        }
    }
}
```

---

## 四、Tool Registry 与动态发现

### 4.1 注册表设计

```rust
// crates/tool-system/src/registry.rs

pub struct ToolRegistry {
    tools: HashMap<String, ToolManifest>,
    packs: HashMap<String, ToolPack>,
    groups: HashMap<String, Vec<String>>,  // "group:fs" → ["read_file", "write_file", ...]
}

impl ToolRegistry {
    /// 注册一个工具包的所有工具
    pub fn register_pack(&mut self, pack: ToolPack);

    /// 按类别列出工具
    pub fn list_by_category(&self, category: ToolCategory) -> Vec<&ToolManifest>;

    /// 搜索工具（名称 + 描述模糊匹配）
    pub fn search(&self, query: &str) -> Vec<&ToolManifest>;

    /// 获取工具详情（含完整 Schema）
    pub fn describe(&self, tool_id: &str) -> Option<&ToolManifest>;

    /// 获取当前可用工具（经权限过滤）
    pub fn available_tools(&self, context: &ToolContext) -> Vec<&ToolManifest>;

    /// 转换为 OMP HostTool 定义列表
    pub fn to_host_tool_definitions(&self, context: &ToolContext) -> Vec<HostToolDefinition>;
}
```

### 4.2 两种发现模式

**模式 A：完整注册**（工具数 < 25）

- 所有工具 Schema 一次性发给模型
- 适用于核心工具集

**模式 B：渐进发现**（工具数 > 25）

- 模型先看到工具类别和搜索接口
- 按任务搜索，按需加载详细 Schema
- 参考 OpenClaw 的 `tool_search` + `tool_describe`

Minds 初期用模式 A（P0/P1 工具数 < 25），P5 阶段引入模式 B。

### 4.3 工具分组

借鉴 OpenClaw 的 group 概念：

```rust
pub fn default_groups() -> HashMap<String, Vec<&'static str>> {
    HashMap::from([
        ("group:desktop-capture", vec!["screenshot", "capture_window", "capture_region"]),
        ("group:desktop-window", vec!["list_windows", "get_active_window", "get_window_bounds"]),
        ("group:git", vec!["git_status", "git_diff", "git_log", "git_branch_list"]),
        ("group:search", vec!["find_files", "search_code", "search_text"]),
        ("group:build", vec!["run_build", "run_tests", "run_lint", "check_types"]),
        ("group:system-info", vec!["system_info", "cpu_usage", "memory_usage", "disk_usage"]),
        ("group:file", vec!["file_info", "file_copy", "file_move", "file_hash"]),
        ("group:image", vec!["image_info", "image_resize", "image_convert", "image_crop"]),
    ])
}
```

---

## 五、工具权限模型

### 5.1 分层策略

借鉴 Zed 的分层优先级 + OpenClaw 的五层组合：

```
硬编码安全规则（路径穿越、rm -rf /、~/.ssh 等）
    ↓ 不可覆盖
注解驱动策略（readOnlyHint → 自动放行；destructiveHint → 必须确认）
    ↓
用户持久化规则（allow/deny 模式匹配）
    ↓
全局策略模式（ReadOnly / AskBeforeWrite / Smart / Yolo）
    ↓
会话级覆盖（本次会话临时允许）
```

### 5.2 权限级别

```rust
pub enum ToolPermission {
    ReadOnly,          // 只读操作
    FileWrite,         // 文件写入
    FileDelete,        // 文件删除
    ProcessExec,       // 进程执行
    NetworkAccess,     // 网络访问
    ScreenCapture,     // 截图
    InputControl,      // 键鼠控制（独立授权）
    SystemConfig,      // 系统配置修改
    AdminRequired,     // 管理员权限
}
```

### 5.3 授权方式

```rust
pub enum Authorization {
    Deny,
    AskEveryTime,
    AllowOnce,
    AllowForSession,
    AllowForWorkspace,
    AlwaysAllow,
}
```

### 5.4 与现有审批系统集成

现有 `crates/runtime/src/approval.rs` 的 `ApprovalPolicy` 已实现路径规则 + 策略模式。MTS 扩展它：

1. 保留 `PathRule` 和 `PolicyMode`
2. 新增 `ToolRule`（按工具 ID 和注解匹配）
3. 新增 `AnnotationPolicy`（readOnlyHint → Allow，destructiveHint → Ask）
4. 审计日志从内存改为 SQLite 持久化（复用 agent-trace 的存储模式）

---

## 六、统一工具结果（ToolResult）

### 6.1 结果模型

```rust
pub struct ToolResult {
    pub status: ToolStatus,
    pub content: Vec<ToolContent>,
    pub metadata: ToolMetadata,
    pub artifacts: Vec<Artifact>,
}

pub enum ToolStatus {
    Success,
    Error { code: String, recoverable: bool },
    Cancelled,
    TimedOut,
}

pub enum ToolContent {
    Text { text: String },
    Json { data: serde_json::Value },
    Image { artifact_id: String },
    File { artifact_id: String },
    Resource { uri: String },
}

pub struct ToolMetadata {
    pub duration_ms: u64,
    pub exit_code: Option<i32>,
    pub tool_version: String,
    pub executor: String,
}

pub struct Artifact {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size: usize,
    pub path: PathBuf,        // 临时目录或永久目录
    pub created_at: chrono::DateTime<chrono::Utc>,
}
```

### 6.2 IsError 约定

借鉴 Windows MCP Server 的 `IsError` 约定：

- **预期失败**（文件不存在、参数错误）→ `ToolStatus::Error` + 模型可读的错误消息
- **基础设施故障**（进程崩溃、网络断开）→ `ToolStatus::Error` + 技术细节
- **两者都不返回 Rust `Err`**，因为 Err 意味着工具执行框架本身出了问题

### 6.3 大内容处理

- 文本 > 32KB → 截断 + Artifact 引用
- 图片 → 始终 Artifact（不 Base64 塞文本）
- 文件 → Artifact + 元数据
- JSON → 保持结构化，但 > 64KB 也截断

---

## 七、OMP 工具桥接方案

### 7.1 选定方案：HostTool 统一桥接

**不选 MCP Server 方案的原因：**

- 增加进程间通信开销
- 需要独立管理 MCP Server 生命周期
- Minds 宿主已经能直接执行这些工具

**不选 Runtime Adapter 方案的原因：**

- RuntimeAdapter 是会话级的，工具应该跨会话持久

**选定方案：**

- 所有 MTS 工具在 Rust 宿主实现
- 通过 `crates/host-tools/` 的 `build_tools()` 注册为 OMP HostTool
- OMP 通过 `host_tool_call` RPC 回调宿主执行
- 宿主侧的 ToolRegistry 管理工具元数据、权限、追踪

### 7.2 注册流程

```
会话启动
    ↓
ToolRegistry 构建可用工具列表（经权限过滤）
    ↓
转换为 Vec<HostTool>（每个工具带 handler 闭包）
    ↓
client.set_custom_tools(host_tools)  → OMP 注册
    ↓
模型调用工具 → host_tool_call → 宿主 handler 执行
    ↓
结果 → HostToolResult → OMP → 模型
```

### 7.3 动态更新

当前 `set_custom_tools` 是全量替换。MTS 支持会话中动态增删：

```rust
// 工具启用/禁用时重新注册
pub fn refresh_tools(&self, client: &omp_rpc::Client) {
    let tools = self.build_host_tools();
    let _ = client.set_custom_tools(tools);
}
```

---

## 八、Desktop Tools Pack 架构

### 8.1 STA 线程单例

借鉴 Windows MCP Server 的 `Desktop.Do()` 模式：

```rust
// crates/tool-desktop/src/sta.rs

/// 所有 COM/UIA 操作序列化到单个 STA 线程
pub struct StaExecutor {
    sender: mpsc::SyncSender<StaCommand>,
}

impl StaExecutor {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::sync_channel(64);
        std::thread::Builder::new()
            .name("desktop-sta".into())
            .spawn(move || {
                // 初始化 COM STA
                // 处理 rx 中的命令
            })
            .unwrap();
        Self { sender: tx }
    }

    pub fn execute<T: Send + 'static>(
        &self,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StaError> {
        let (tx, rx) = mpsc::channel();
        self.sender.send(StaCommand::Run(Box::new(move || {
            let result = f();
            let _ = tx.send(result);
        })))?;
        rx.recv().map_err(|_| StaError::Disconnected)
    }
}
```

### 8.2 截图能力

**优先复用 Glass Broker？**

Glass Broker（`crates/glass-broker/`）使用 Windows Graphics Capture API，但它是为液态玻璃渲染设计的单例捕获，不适合通用截图。MTS 需要独立的截图模块：

- **全屏/显示器截图**：Desktop Duplication API（DXGI）
- **窗口截图**：`PrintWindow` 或 `BitBlt`（支持不在前台的窗口）
- **区域截图**：从全屏截图中裁剪
- **混合 DPI**：Per-Monitor DPI Aware v2

```rust
// crates/tool-desktop/src/screenshot.rs

pub struct ScreenshotTool {
    sta: Arc<StaExecutor>,
}

impl ScreenshotTool {
    pub fn capture_fullscreen(&self) -> Result<ImageArtifact, ToolError>;
    pub fn capture_display(&self, display_id: u32) -> Result<ImageArtifact, ToolError>;
    pub fn capture_window(&self, hwnd: isize) -> Result<ImageArtifact, ToolError>;
    pub fn capture_region(&self, rect: Rect) -> Result<ImageArtifact, ToolError>;
}
```

### 8.3 断路器

借鉴 desk-mcp 的断路器模式：

```rust
pub struct CircuitBreaker {
    failures: AtomicU32,
    cooldown: Duration,
    last_failure: Mutex<Option<Instant>>,
}

impl CircuitBreaker {
    /// 连续 3 次失败后进入冷却期
    pub fn record_failure(&self);
    pub fn is_open(&self) -> bool;
    pub fn record_success(&self);
}
```

---

## 九、Tool Pack 与第三方扩展

### 9.1 Tool Pack Manifest

```rust
pub struct ToolPackManifest {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub license: String,
    pub platform: Vec<Platform>,
    pub tools: Vec<ToolManifest>,
    pub dependencies: Vec<Dependency>,
    pub permissions_required: Vec<ToolPermission>,
    pub entry_point: EntryPoint,
    pub minds_version: String,      // 兼容的 Minds 版本
    pub compatible_runtimes: Vec<String>,
}

pub enum EntryPoint {
    Native,                         // Rust crate
    McpServer { cmd: String, args: Vec<String> },
    Script { runtime: ScriptRuntime, path: String },
}
```

### 9.2 工具来源

| 来源       | 说明                      | 安装方式           |
| ---------- | ------------------------- | ------------------ |
| 内置       | Minds 自带的 Tool Packs   | 随应用安装         |
| 用户本地   | 用户自己开发的工具包      | 指定目录           |
| 官方       | Minds 团队发布的扩展包    | 应用内安装         |
| 第三方     | 社区开发的工具包          | 应用内安装（审查） |
| MCP Server | 外部 MCP 服务器提供的工具 | 配置 stdio/HTTP    |

### 9.3 Tool / Script / Skill / Recipe 区分

| 概念       | 职责                         | 形态                               |
| ---------- | ---------------------------- | ---------------------------------- |
| **Tool**   | 原子操作（截图、git status） | ToolManifest + Executor            |
| **Script** | Tool 背后的执行实现          | PowerShell / Python / Rust         |
| **Skill**  | 教 Agent 何时/如何使用工具   | SKILL.md（兼容 Agent Skills 规范） |
| **Recipe** | 可复用的固定工作流           | YAML（打包指令+工具+参数+重试）    |
| **MCP**    | 外部工具接入协议             | JSON-RPC 2.0 over stdio/HTTP       |

---

## 十、Tool Library UI 设计要点

### 10.1 页面结构

1. **Tool Library** — 工具包列表 + 搜索 + 分类筛选
2. **Tool Pack Detail** — 包信息 + 包含工具 + 权限 + 安装/卸载
3. **Tool Detail** — Schema + 权限 + 平台 + 测试入口 + 最近执行记录
4. **Tool Permissions** — 统一权限管理
5. **Tool Execution History** — 调用时间 + 来源 + 参数 + 结果 + Artifact

### 10.2 视觉要求

- 遵循现有 Design System 和 Native Liquid Glass Material System
- 不重新设计 UI，复用现有组件
- 前端文件遵守 400 行上限

---

## 十一、分阶段实施路线

### P0：基础架构（预计 3-5 天）

| 任务                       | 产出                                                       |
| -------------------------- | ---------------------------------------------------------- |
| 新建 `crates/tool-system/` | ToolManifest、ToolRegistry、ToolExecutor trait、ToolResult |
| Schema 验证                | 基于 JSON Schema 的参数校验                                |
| 权限管理器                 | 扩展现有审批引擎，注解驱动策略                             |
| Artifact 系统              | 临时文件管理、大内容分流                                   |
| Trace 集成                 | Agent-Trace SpanKind::Tool 对接                            |
| 审计持久化                 | SQLite 审计日志（复用 agent-trace storage 模式）           |
| OMP 桥接                   | ToolRegistry → HostTool 转换                               |

### P1：首批内置工具（预计 5-7 天）

| 工具              | 执行器               | 权限          |
| ----------------- | -------------------- | ------------- |
| screenshot        | Native (DXGI)        | ScreenCapture |
| capture_window    | Native (PrintWindow) | ScreenCapture |
| capture_region    | Native (裁剪)        | ScreenCapture |
| list_windows      | System (Win32)       | ReadOnly      |
| get_active_window | System (Win32)       | ReadOnly      |
| get_display_info  | System (Win32)       | ReadOnly      |
| git_status        | Native (git CLI)     | ReadOnly      |
| git_diff          | Native (git CLI)     | ReadOnly      |
| find_files        | Native (Rust)        | ReadOnly      |
| search_code       | Native (Rust)        | ReadOnly      |
| run_tests         | Script (cargo/bun)   | ProcessExec   |
| check_types       | Script (tsc/cargo)   | ProcessExec   |
| file_info         | Native (Rust)        | ReadOnly      |
| image_info        | Native (image crate) | ReadOnly      |
| image_resize      | Native (image crate) | FileWrite     |
| system_info       | System (Win32)       | ReadOnly      |
| memory_usage      | System (Win32)       | ReadOnly      |
| list_processes    | System (Win32)       | ReadOnly      |

### P2：桌面自动化

- UI Automation（UIA）
- get_ui_tree、find_ui_element
- click_element、type_text、press_shortcut、scroll
- STA 线程单例 + 断路器

### P3：Tool Library UI

- 工具列表页面
- 工具包管理
- 工具搜索
- 工具详情
- 权限管理页面
- 执行历史页面

### P4：MCP 与第三方工具包

- MCP Server 生命周期管理
- Tool Pack 安装/卸载
- 版本管理
- 依赖检查

### P5：动态工具发现

- Tool Search 接口
- 按任务加载
- 工具预算控制（< 25 工具）
- Token 优化

### P6：更多工具包

- PDF 处理
- Audio/Video（FFmpeg）
- Browser 自动化
- System Diagnostics
- Embedded Development（可选）

---

## 十二、关键设计决策记录

### D1：HostTool 而非 MCP Server

**决策**：MTS 内置工具通过 HostTool 机制提供给 OMP，不作为独立 MCP Server。  
**原因**：减少进程间通信开销；宿主已能直接执行；MCP Server 保留给第三方扩展。

### D2：注解即策略

**决策**：ToolAnnotations 的 `readOnlyHint`、`destructiveHint` 直接驱动权限决策。  
**来源**：Windows MCP Server 的成功实践。  
**效果**：只读工具自动放行，破坏性工具必须确认，减少审批疲劳。

### D3：STA 线程单例

**决策**：Desktop Tools Pack 使用专用 STA 线程序列化所有 COM/UIA 操作。  
**来源**：Windows MCP Server 的 `Desktop.Do()` 模式。  
**原因**：COM 要求 STA；多 STA 线程会导致 UIA 元素引用失效。

### D4：渐进发现

**决策**：初期完整注册（< 25 工具），后期引入 Tool Search。  
**原因**：Goose 建议 < 25 工具最佳性能；OpenClaw 的 tool_search 验证了渐进发现可行。

### D5：复用审批引擎

**决策**：MTS 权限管理器扩展现有 `crates/runtime/src/approval.rs`，不重写。  
**原因**：已有路径规则 + 策略模式 + 审计，完全运行时无关。

---

## 十三、风险与缓解

| 风险               | 缓解                                   |
| ------------------ | -------------------------------------- |
| STA 线程死锁       | 断路器 + 超时毒化 + 自动重建           |
| 截图性能（4K/HDR） | Desktop Duplication API + 降采样       |
| 工具数量膨胀       | 工具预算 + 渐进发现 + 分组             |
| 第三方工具包安全   | 代码审查 + 哈希校验 + 权限声明         |
| OMP 不识别新工具   | HostTool 是 OMP 官方接口，兼容性有保证 |
| 多显示器混合 DPI   | Per-Monitor DPI Aware v2 + 坐标转换    |
