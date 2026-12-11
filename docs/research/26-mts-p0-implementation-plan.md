# MTS P0 实施计划：基础架构

> 状态：待实施  
> 日期：2026-12-11  
> 依赖：`docs/research/25-mts-architecture.md`

---

## 一、目标

建立 MTS 核心基础设施，让一个工具从定义到执行到结果返回的完整闭环跑通。

验收标准：

1. 能定义一个 ToolManifest 并注册到 ToolRegistry
2. 工具调用经过权限检查
3. 参数经过 Schema 验证
4. 执行结果标准化为 ToolResult
5. 大内容分流到 Artifact
6. 执行记录进入 Agent-Trace
7. 审计日志持久化到 SQLite
8. 通过 HostTool 桥接暴露给 OMP

---

## 二、新建 Crate：`crates/tool-system/`

### 2.1 模块结构

```
crates/tool-system/
├── Cargo.toml
└── src/
    ├── lib.rs              ← 公共 API
    ├── manifest.rs         ← ToolManifest、ToolCategory、ToolAnnotations
    ├── registry.rs         ← ToolRegistry、ToolPack、工具分组
    ├── executor.rs         ← ToolExecutor trait、ExecutorRef 路由
    ├── result.rs           ← ToolResult、ToolContent、ToolStatus
    ├── artifact.rs         ← Artifact、临时文件管理
    ├── permission.rs       ← ToolPermissionManager（扩展审批引擎）
    ├── validate.rs         ← JSON Schema 参数验证
    ├── audit.rs            ← 审计日志（SQLite 持久化）
    └── omp_bridge.rs       ← ToolManifest → HostTool 转换
```

### 2.2 依赖

```toml
[dependencies]
minds-runtime = { path = "../runtime" }
minds-agent-trace = { path = "../agent-trace" }
omp-rpc = { path = "../vendor/omp-rpc" }
serde = { workspace = true }
serde_json = { workspace = true }
jsonschema = "0.28"         # JSON Schema 验证
chrono = { version = "0.4", features = ["serde"] }
uuid = { version = "1", features = ["v4"] }
rusqlite = { version = "0.32", features = ["bundled"] }
tracing = { workspace = true }
thiserror = "2"
```

### 2.3 关键接口

```rust
// manifest.rs
pub struct ToolManifest { ... }
pub enum ToolCategory { Desktop, Developer, FileMedia, System, Browser, ... }
pub struct ToolAnnotations { read_only_hint: bool, destructive_hint: bool, ... }
pub struct ExecutionPolicy { timeout_ms: u64, cancellable: bool, max_output_bytes: usize }

// registry.rs
pub struct ToolRegistry { ... }
impl ToolRegistry {
    pub fn new() -> Self;
    pub fn register(&mut self, tool: ToolManifest);
    pub fn register_pack(&mut self, pack: ToolPack);
    pub fn get(&self, id: &str) -> Option<&ToolManifest>;
    pub fn search(&self, query: &str) -> Vec<&ToolManifest>;
    pub fn list_by_category(&self, category: ToolCategory) -> Vec<&ToolManifest>;
    pub fn available(&self, ctx: &ToolContext) -> Vec<&ToolManifest>;
}

// executor.rs
pub trait ToolExecutor: Send + Sync {
    fn execute(&self, tool: &ToolManifest, args: serde_json::Value, ctx: &ExecutionContext)
        -> Result<ToolResult, ToolError>;
}

pub struct ExecutionContext {
    pub session_id: String,
    pub workspace: Option<PathBuf>,
    pub timeout: Duration,
    pub cancel: CancellationToken,
    pub trace: Option<&mut TraceRecorder>,
}

// result.rs
pub struct ToolResult {
    pub status: ToolStatus,
    pub content: Vec<ToolContent>,
    pub metadata: ToolMetadata,
    pub artifacts: Vec<Artifact>,
}

// permission.rs
pub struct ToolPermissionManager {
    policy: ApprovalPolicy,      // 复用现有
    annotation_rules: Vec<AnnotationRule>,
}
impl ToolPermissionManager {
    pub fn check(&self, tool: &ToolManifest, args: &serde_json::Value)
        -> PermissionDecision;
}

// artifact.rs
pub struct ArtifactStore {
    temp_dir: PathBuf,
    permanent_dir: PathBuf,
}
impl ArtifactStore {
    pub fn create(&self, name: &str, mime: &str, data: &[u8]) -> Result<Artifact>;
    pub fn create_from_path(&self, name: &str, path: &Path) -> Result<Artifact>;
    pub fn cleanup(&self, older_than: Duration) -> Result<usize>;
}

// audit.rs
pub struct AuditLog {
    db: rusqlite::Connection,
}
impl AuditLog {
    pub fn open(path: &Path) -> Result<Self>;
    pub fn record(&self, entry: &AuditEntry) -> Result<()>;
    pub fn query(&self, filter: &AuditFilter) -> Result<Vec<AuditEntry>>;
}
```

---

## 三、实施步骤

### Step 1：ToolManifest 与 ToolRegistry（0.5 天）

- 实现 `manifest.rs`：ToolManifest、ToolCategory、ToolAnnotations、ExecutionPolicy
- 实现 `registry.rs`：ToolRegistry（HashMap 存储，search 用简单字符串匹配）
- 单元测试：注册、查询、搜索、分组展开
- 不依赖外部 crate，纯数据结构

### Step 2：ToolResult 与 Artifact（0.5 天）

- 实现 `result.rs`：ToolResult、ToolContent、ToolStatus、ToolMetadata
- 实现 `artifact.rs`：ArtifactStore（临时目录 + 永久目录）
- 大内容截断逻辑（> 32KB 文本 → 截断 + Artifact 引用）
- 单元测试：结果构造、截断、Artifact 创建/清理

### Step 3：Schema 验证（0.5 天）

- 实现 `validate.rs`：基于 `jsonschema` crate 的参数验证
- 错误消息模型可读（"参数 'path' 应为 string，收到 number"）
- 单元测试：必填参数、类型错误、路径安全

### Step 4：权限管理器（1 天）

- 实现 `permission.rs`：扩展 `crates/runtime/src/approval.rs`
- 注解驱动：readOnlyHint → Allow；destructiveHint → Ask
- 工具级规则（按 tool_id 匹配）
- 与现有 PathRule 共存
- 单元测试：注解放行、破坏性确认、deny 不放松

### Step 5：审计持久化（0.5 天）

- 实现 `audit.rs`：SQLite 审计日志
- 表结构：id, timestamp, session_id, tool_id, args_hash, status, duration_ms
- 参数哈希（SHA-256），不存原始值
- 容量限制（最近 10000 条）
- 单元测试：记录、查询、容量淘汰

### Step 6：ToolExecutor trait 与路由（0.5 天）

- 实现 `executor.rs`：ToolExecutor trait、ExecutionContext
- NativeExecutor 框架（闭包注册表）
- 超时和取消支持（`tokio::time::timeout` + `CancellationToken`）
- 单元测试：超时、取消、错误处理

### Step 7：OMP 桥接（0.5 天）

- 实现 `omp_bridge.rs`：ToolManifest → HostTool 转换
- ToolRegistry → Vec<HostTool> 批量转换
- 集成到 `crates/runtime-omp/src/lib.rs` 替换现有 `minds_host_tools::build_tools()`
- 集成测试：注册 → OMP 发现 → 调用 → 结果返回

### Step 8：Trace 集成（0.5 天）

- 在 executor 层接入 TraceRecorder
- 每次工具调用 → begin_tool_span → finish_tool_span
- 记录参数、结果、耗时、错误
- 单元测试：span 创建/关闭、内容 offload

---

## 四、总计

| Step     | 任务                    | 预计       |
| -------- | ----------------------- | ---------- |
| 1        | ToolManifest + Registry | 0.5 天     |
| 2        | ToolResult + Artifact   | 0.5 天     |
| 3        | Schema 验证             | 0.5 天     |
| 4        | 权限管理器              | 1 天       |
| 5        | 审计持久化              | 0.5 天     |
| 6        | ToolExecutor + 路由     | 0.5 天     |
| 7        | OMP 桥接                | 0.5 天     |
| 8        | Trace 集成              | 0.5 天     |
| **合计** |                         | **4.5 天** |

---

## 五、验收清单

- [ ] `cargo check -p minds-tool-system` 零警告
- [ ] `cargo test -p minds-tool-system` 全部通过
- [ ] 端到端：定义工具 → 注册 → OMP 发现 → 调用 → 结果返回 → Trace 记录 → 审计持久化
- [ ] 权限：readOnlyHint 工具自动放行；destructiveHint 工具触发审批
- [ ] Schema：错误参数返回模型可读的错误消息
- [ ] Artifact：截图等大内容不塞模型上下文
- [ ] 超时：超时工具返回 TimedOut 状态
- [ ] 取消：取消的工具不泄漏资源
- [ ] `cargo check` 全 workspace 零警告
- [ ] `bun run check` 前端门禁通过
