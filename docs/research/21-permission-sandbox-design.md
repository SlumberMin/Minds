# 21 · Sandbox 与 Permission 增强设计

> 2026-12-10 · 基于 ADR-0012 已落地的审批裁决体系，设计细粒度权限维度、多级 Allowance、审计追踪与 Capability Registry 集成方案。

---

## 1. 现状分析

### 1.1 已有能力（ADR-0012）

| 能力                                                  | 实现位置                            | 成熟度            |
| ----------------------------------------------------- | ----------------------------------- | ----------------- |
| 路径规则求值（glob / 目录前缀 / 首条命中 / fallback） | `crates/runtime/src/approval.rs`    | 完全成熟，23 测试 |
| 审批模式（read-only / ask-before-write / yolo）       | `crates/runtime-omp/src/startup.rs` | 完全成熟          |
| 预设 + 自定义规则表                                   | `settings.json` → `approvalPolicy`  | 完全成熟          |
| 生命周期 Hook（PermissionRequest 脚本）               | `crates/runtime/src/hooks.rs`       | 完全成熟          |
| 宿主裁决 + 转发前复核                                 | `crates/runtime/src/approval.rs`    | 完全成熟          |
| Tauri 沙箱（workspace 包含、相对路径）                | `crates/workspace/`                 | 完全成熟，36 测试 |

### 1.2 缺口

| 缺口                            | 影响                                                                                             | 严重度 |
| ------------------------------- | ------------------------------------------------------------------------------------------------ | ------ |
| **无细粒度权限维度**            | 文件读/写/执行/网络/浏览器自动化/桌面自动化/MCP 工具共用同一套路径规则，无法区分"允许读但禁止写" | 高     |
| **无会话级 / 项目级 Allowance** | 用户只能选"每次都问"或"永远允许"，缺少中间地带                                                   | 高     |
| **无审计追踪**                  | 无法回溯"某个权限决策何时发生、因为什么规则"                                                     | 中     |
| **无 Capability Registry**      | MCP / Skill / Agent / Hook 各有管理 UI，但无统一注册表声明所需权限                               | 中     |
| **无沙箱等级**                  | 工具执行没有分级（安全 / 需确认 / 危险），所有操作走同一审批路径                                 | 中     |

---

## 2. 权限维度设计

### 2.1 八维独立权限

权限维度**不合并、不折叠**为单一开关。每个维度独立求值，互不影响。

```rust
/// 权限维度——每个维度独立求值，互不干扰。
///
/// 设计原则：
/// - 维度是不可组合的原子能力，不是角色。
/// - 新增维度需要 ADR，不允许在调用点自行扩展。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDimension {
    /// 读取工作区内的文件（含目录列表）
    FileReadWorkspace,
    /// 写入工作区内的文件（含创建、删除、重命名）
    FileWriteWorkspace,
    /// 写入工作区外的文件（需要绝对路径 + 包含检查豁免）
    FileWriteOutside,
    /// 执行系统命令（shell、脚本、二进制）
    CommandExecution,
    /// 发起网络请求（HTTP / WebSocket / TCP）
    NetworkAccess,
    /// 浏览器自动化（Playwright / CDP）
    BrowserAutomation,
    /// 桌面自动化（键鼠模拟、屏幕捕获）
    DesktopAutomation,
    /// MCP 工具调用（每个 MCP server 可进一步细分）
    McpToolExecution,
}
```

### 2.2 维度与现有路径规则的关系

现有路径规则（`approval.rs` 中的 `PathRule`）继续负责**文件维度的路径级求值**。新增的维度在路径规则之上构成**第一道门**：

```
请求到达
  │
  ▼
① 维度门控：该维度是否允许？
  │  Allow → 进入路径规则（仅文件维度）
  │  Deny  → 直接拒绝
  │  Ask   → 弹出审批卡片
  │
  ▼
② 路径规则求值（仅 FileRead/Write 维度）
  │  命中 allow → 放行
  │  命中 deny  → 拒绝
  │  无命中     → 按模式 fallback
  │
  ▼
③ 生命周期 Hook（PermissionRequest 脚本）
  │  deny → 拒绝
  │  其他 → 放行
  │
  ▼
④ 审计记录
```

### 2.3 维度到 Capability 的映射

每个 Capability（MCP server / Skill / Agent）在注册时声明所需维度：

```rust
/// Capability 声明——注册到 Capability Registry 时提供。
pub struct CapabilityManifest {
    pub id: CapabilityId,
    pub name: String,
    pub kind: CapabilityKind,       // McpServer / Skill / Agent / Hook
    pub required_dimensions: Vec<PermissionDimension>,
    pub sandbox_level: SandboxLevel,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxLevel {
    /// 只读操作，无副作用（文件读取、搜索、AST 分析）
    Safe,
    /// 有副作用但可逆（文件编辑、Git 操作）
    Moderate,
    /// 不可逆或跨边界（网络请求、命令执行、工作区外写入）
    Dangerous,
    /// 完全自主（浏览器自动化、桌面自动化）
    Unrestricted,
}
```

---

## 3. Allowance 作用域

### 3.1 五级 Allowance

用户对每个 `(维度, 目标)` 组合的决策，存储为带作用域的 Allowance：

```rust
/// Allowance 作用域——决策的影响范围。
///
/// 优先级：Deny > AllowGlobal > AllowProject > AllowSession > Ask
/// Deny 永远不能被覆盖（宿主只能收紧原则，ADR-0012 §5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllowanceScope {
    /// 永远拒绝（不可被其他 Allowance 覆盖）
    Deny,
    /// 每次都询问（默认行为）
    Ask,
    /// 本次会话内允许（会话关闭即失效）
    AllowSession,
    /// 本项目内允许（按 workspace_id 匹配）
    AllowProject,
    /// 永远允许（跨项目、跨会话）
    AllowGlobal,
}

/// 一条 Allowance 记录。
pub struct Allowance {
    pub id: AllowanceId,
    pub dimension: PermissionDimension,
    /// 可选的目标限定（路径 glob、MCP server name、URL pattern 等）
    pub target: Option<AllowanceTarget>,
    pub scope: AllowanceScope,
    pub created_at: Timestamp,
    pub created_by: AllowanceSource,  // User / PresetRule / Hook
    pub session_id: Option<SessionId>,
    pub workspace_id: Option<WorkspaceId>,
}

/// Allowance 目标的细化匹配。
pub enum AllowanceTarget {
    /// 路径 glob（用于文件维度）
    PathGlob(String),
    /// MCP server 名称（用于 McpToolExecution）
    McpServer(String),
    /// URL pattern（用于 NetworkAccess）
    UrlPattern(String),
    /// 命令 pattern（用于 CommandExecution）
    CommandPattern(String),
    /// 不限定（整个维度）
    Any,
}
```

### 3.2 求值顺序

```rust
/// 权限求值结果。
pub enum PermissionVerdict {
    /// 允许放行
    Allowed {
        reason: AllowanceReason,
        allowance_id: Option<AllowanceId>,
    },
    /// 需要用户确认
    AskUser {
        dimension: PermissionDimension,
        target: Option<AllowanceTarget>,
        suggested_scope: AllowanceScope,
    },
    /// 拒绝
    Denied {
        reason: DenyReason,
        allowance_id: Option<AllowanceId>,
    },
}

/// 求值算法：
///
/// 1. 查找所有匹配的 Deny Allowance → 有则直接 Denied
/// 2. 查找 AllowGlobal → 有则 Allowed
/// 3. 查找 AllowProject（匹配 workspace_id）→ 有则 Allowed
/// 4. 查找 AllowSession（匹配 session_id）→ 有则 Allowed
/// 5. 进入路径规则求值（仅文件维度）
/// 6. 进入 Hook 求值
/// 7. 按审批模式 fallback（read-only → Deny, ask → AskUser, yolo → Allowed）
fn evaluate(
    &self,
    dimension: PermissionDimension,
    target: &AllowanceTarget,
    session_id: &SessionId,
    workspace_id: &WorkspaceId,
) -> PermissionVerdict { ... }
```

---

## 4. 审计追踪

### 4.1 数据模型

每次权限决策（无论允许还是拒绝）都写入审计日志：

```rust
/// 审计记录——每次权限决策的不可变快照。
pub struct AuditEntry {
    pub id: AuditId,               // UUID v7
    pub timestamp: Timestamp,
    pub session_id: SessionId,
    pub workspace_id: Option<WorkspaceId>,
    pub dimension: PermissionDimension,
    pub target: AllowanceTarget,
    pub verdict: AuditVerdict,      // Allowed / Denied / AskUser
    pub reason: AuditReason,        // 命中了哪条规则 / Allowance
    pub tool_name: Option<String>,  // 触发此决策的工具名
    pub user_action: Option<UserAction>, // 如果产生了用户交互，记录用户的选择
}

pub enum AuditReason {
    AllowanceMatched(AllowanceId),
    PathRuleMatched(PathRuleId),
    HookDenied { hook_name: String },
    ModeFallback(ApprovalMode),
    DimensionDefault,               // 无显式规则时的默认行为
}
```

### 4.2 存储

审计日志存储在独立的 SQLite 表中，与 Trace 系统共用同一个数据库文件：

```sql
CREATE TABLE permission_audit (
    id TEXT PRIMARY KEY,                -- UUID v7
    timestamp INTEGER NOT NULL,         -- Unix ms
    session_id TEXT NOT NULL,
    workspace_id TEXT,
    dimension TEXT NOT NULL,            -- PermissionDimension serde name
    target_type TEXT NOT NULL,          -- AllowanceTarget variant
    target_value TEXT,                  -- glob / server name / URL pattern
    verdict TEXT NOT NULL,              -- allowed / denied / ask_user
    reason_type TEXT NOT NULL,          -- AuditReason variant
    reason_detail TEXT,                 -- JSON: allowance_id / rule_id / hook_name
    tool_name TEXT,
    user_action TEXT                    -- JSON: { choice, scope }
);

-- 按时间查询（审计面板默认视图）
CREATE INDEX idx_audit_timestamp ON permission_audit(timestamp);
-- 按会话查询（Trace 关联）
CREATE INDEX idx_audit_session ON permission_audit(session_id);
-- 按维度统计（权限管理面板）
CREATE INDEX idx_audit_dimension ON permission_audit(dimension);
```

### 4.3 保留策略

- 默认保留 90 天，可在设置中调整（30 / 90 / 180 / 365 / 永久）
- 过期条目由后台任务自动清理（应用启动时检查一次）
- 导出功能：支持导出为 JSONL（用于调试或合规）

---

## 5. Capability Registry

### 5.1 设计目标

将分散在 MCP / Skill / Agent / Hook 各处的能力注册到一个统一注册表，提供：

1. 所有可用能力的单一视图
2. 每个能力声明所需权限维度
3. 按沙箱等级分类
4. 用户可在一个面板中管理所有能力

### 5.2 Rust 类型

```rust
/// Capability Registry——所有已注册能力的权威来源。
pub struct CapabilityRegistry {
    capabilities: HashMap<CapabilityId, CapabilityEntry>,
    /// 按 kind 索引，加速按类型查询
    by_kind: HashMap<CapabilityKind, Vec<CapabilityId>>,
}

pub struct CapabilityEntry {
    pub manifest: CapabilityManifest,
    pub status: CapabilityStatus,
    pub permission_overrides: Vec<Allowance>,  // 用户对该能力的特殊权限设定
    pub last_used: Option<Timestamp>,
    pub audit_count: u64,                       // 累计触发审计次数
}

pub enum CapabilityStatus {
    /// 已启用，正常使用
    Active,
    /// 已禁用（用户手动关闭）
    Disabled,
    /// 因权限不足而不可用
    PermissionBlocked { missing: Vec<PermissionDimension> },
    /// 已卸载但保留配置
    Uninstalled,
}

pub enum CapabilityKind {
    McpServer,
    Skill,
    Agent,
    Hook,
    BuiltinTool,
}
```

### 5.3 注册来源

| 来源        | 发现方式                                 | 时机                  |
| ----------- | ---------------------------------------- | --------------------- |
| MCP Server  | 解析 `~/.omp/agent/mcp.json`             | 应用启动 + 设置变更时 |
| Skill       | `omp skill list --json`                  | 应用启动 + 设置变更时 |
| Agent       | 扫描用户/项目 `*.md`                     | 应用启动 + 文件变更时 |
| Hook        | `settings.json` → `approvalPolicy.hooks` | 设置变更时            |
| BuiltinTool | 代码硬编码（文件读写、搜索等）           | 编译期                |

### 5.4 与现有设置页的关系

现有设置页（`features/settings/`）中 MCP / Skill / Agent 各有独立面板。Capability Registry 不替换这些面板，而是在它们之上提供：

1. **统一数据源**：各面板从 Registry 读取能力列表，而非各自发现
2. **权限管理入口**：新增"权限"面板，展示所有维度的 Allowance 和审计记录
3. **渐进迁移**：现有面板保持不变，逐步将发现逻辑迁移到 Registry

---

## 6. 存储方案

### 6.1 数据库选择

扩展现有审批 SQLite 数据库（或新建 `permissions.db`），与 Trace 系统共用同一数据目录：

```
~/.minds/
  ├── settings.json           # 审批策略、Hook 配置
  ├── minds.db                # 统一数据库
  │   ├── traces              # Trace 系统
  │   ├── spans               # Trace 系统
  │   ├── permission_audit    # 审计日志（本设计新增）
  │   ├── allowances          # Allowance 记录（本设计新增）
  │   └── capabilities        # Capability 注册表缓存（本设计新增）
  └── ...
```

### 6.2 Allowance 表

```sql
CREATE TABLE allowances (
    id TEXT PRIMARY KEY,
    dimension TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_value TEXT,
    scope TEXT NOT NULL,            -- deny / ask / allow_session / allow_project / allow_global
    session_id TEXT,                -- AllowSession 时必填
    workspace_id TEXT,              -- AllowProject 时必填
    created_at INTEGER NOT NULL,
    created_by TEXT NOT NULL,       -- user / preset_rule / hook
    revoked_at INTEGER,             -- 非空表示已撤销
    UNIQUE(dimension, target_type, target_value, scope, session_id, workspace_id)
);

CREATE TABLE capabilities (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,             -- mcp_server / skill / agent / hook / builtin_tool
    required_dimensions TEXT,       -- JSON array
    sandbox_level TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    last_used INTEGER,
    audit_count INTEGER DEFAULT 0,
    metadata TEXT                   -- JSON: 来源特定信息
);
```

### 6.3 迁移路径

从当前 ADR-0012 体系迁移到新权限系统，分三步：

**第一步（无破坏性）**：新增 `permission_audit` 和 `allowances` 表，现有路径规则继续工作。新系统作为"旁路"记录审计日志。

**第二步（渐进启用）**：用户可在设置中为特定维度启用 Allowance 管理。未启用的维度仍走旧路径规则。

**第三步（完全切换）**：所有维度都纳入新系统。旧路径规则作为文件维度的子求值器保留。

```rust
/// 迁移状态——记录在 settings.json 中。
pub struct PermissionMigrationState {
    /// 审计旁路是否启用（第一步）
    pub audit_enabled: bool,
    /// 已启用 Allowance 的维度列表（第二步）
    pub enabled_dimensions: Vec<PermissionDimension>,
    /// 是否完成完全切换（第三步）
    pub fully_migrated: bool,
}
```

---

## 7. UI 设计

### 7.1 权限管理面板

在设置页新增"权限"面板（`features/settings/ui/permissions-panel.tsx`）：

**维度概览区**

```
┌─────────────────────────────────────────────────────┐
│  权限管理                                            │
├─────────────────────────────────────────────────────┤
│                                                     │
│  文件读取（工作区内）    ████████████░░  Allow-Global │
│  文件写入（工作区内）    ████████████░░  Allow-Global │
│  文件写入（工作区外）    ░░░░░░░░░░░░░░  Ask         │
│  命令执行               ██████░░░░░░░░░  Allow-Project│
│  网络访问               ░░░░░░░░░░░░░░░  Ask         │
│  浏览器自动化           ░░░░░░░░░░░░░░░  Ask         │
│  桌面自动化             █░░░░░░░░░░░░░░  Deny        │
│  MCP 工具执行           ████████░░░░░░░░  Allow-Session│
│                                                     │
│  █ Allow  ░ Ask  ░ Deny                             │
│  最近审计：3 条允许 / 1 条拒绝（过去 24 小时）        │
└─────────────────────────────────────────────────────┘
```

**Allowance 列表区**

点击某个维度展开该维度下的所有 Allowance 记录：

```
┌─────────────────────────────────────────────────────┐
│  命令执行 — Allowance 列表                           │
├─────────────────────────────────────────────────────┤
│                                                     │
│  ● Allow-Global   bun run *                         │
│    创建于 2026-12-08 · 命中 47 次                    │
│    [撤销] [编辑]                                     │
│                                                     │
│  ● Allow-Project  cargo check                       │
│    项目：minds · 创建于 2026-12-09 · 命中 12 次      │
│    [撤销] [编辑]                                     │
│                                                     │
│  ● Deny           rm -rf /*                          │
│    创建于 2026-12-07 · 命中 0 次                     │
│    [撤销] [编辑]                                     │
│                                                     │
│  [+ 新增 Allowance]                                 │
└─────────────────────────────────────────────────────┘
```

**审计日志区**

```
┌─────────────────────────────────────────────────────┐
│  审计日志（过去 24 小时）                    [导出]  │
├─────────────────────────────────────────────────────┤
│                                                     │
│  14:32:01  ✅ 命令执行   bun run check     Allow-Global│
│  14:31:55  ✅ 文件读取   src/lib.rs        Allow-Global│
│  14:31:50  ❌ 网络访问   api.example.com   Deny      │
│  14:30:12  ✅ MCP 工具   godot-ai/run      Allow-Session│
│                                                     │
│  显示 4 / 共 47 条                        [加载更多] │
└─────────────────────────────────────────────────────┘
```

### 7.2 Capability 面板

在设置页新增"能力"面板（`features/settings/ui/capabilities-panel.tsx`）：

```
┌─────────────────────────────────────────────────────┐
│  能力管理                                            │
├─────────────────────────────────────────────────────┤
│  [全部] [MCP] [Skill] [Agent] [Hook] [内置工具]     │
├─────────────────────────────────────────────────────┤
│                                                     │
│  🟢 godot-ai (MCP)                    [Safe]       │
│     需要：MCP 工具执行                               │
│     最近使用：2 分钟前 · 累计调用 147 次             │
│     [启用/禁用] [权限详情]                           │
│                                                     │
│  🟢 coding-agent (Agent)              [Moderate]    │
│     需要：文件读写、命令执行                          │
│     最近使用：5 分钟前 · 累计调用 89 次              │
│     [启用/禁用] [权限详情]                           │
│                                                     │
│  🔴 desktop-ctrl (MCP)                [Unrestricted]│
│     需要：桌面自动化                                  │
│     状态：被拒绝（用户 Deny 了桌面自动化维度）        │
│     [启用/禁用] [权限详情]                           │
│                                                     │
└─────────────────────────────────────────────────────┘
```

### 7.3 审批卡片增强

现有审批卡片（`features/conversation/ui/interactions/`）增加 Allowance scope 选择：

```
┌─────────────────────────────────────────┐
│  ⚠️ 命令执行请求                        │
│                                         │
│  cargo build --release                  │
│                                         │
│  沙箱等级：Moderate                     │
│                                         │
│  [批准] [拒绝]                          │
│  批准时：○ 仅此次 ○ 本次会话            │
│         ○ 本项目   ○ 永远               │
└─────────────────────────────────────────┘
```

---

## 8. 集成点

### 8.1 与 Runtime Adapter 的集成

`RuntimeAdapter` trait 不直接感知权限系统。权限求值在宿主层（`crates/runtime/src/approval.rs`）完成，结果通过现有的审批帧协议传递给 OMP。

```
RuntimeEvent::UiRequested { kind: Approval(request) }
  │
  ▼
宿主 ApprovalEngine::evaluate(dimension, target, session, workspace)
  │
  ├── Allowed → 自动构造 approve 答复（模拟用户选择）
  ├── AskUser → 推入审批队列，等待用户交互
  └── Denied  → 自动构造 deny 答复
```

### 8.2 与 Trace 系统的集成

每次权限决策产生一个 `Approval` Span（Trace 系统的 10 种 SpanKind 之一）：

```rust
pub struct ApprovalAttrs {
    pub dimension: PermissionDimension,
    pub target: String,
    pub verdict: AuditVerdict,
    pub reason: String,
    pub wait_duration_ms: Option<u64>,  // 用户等待时间
    pub user_chose_scope: Option<AllowanceScope>,
}
```

### 8.3 与 Tauri 沙箱的集成

现有 Tauri 沙箱（workspace 包含、相对路径、符号链接检查）继续作为**操作系统级**的安全边界。权限系统是**应用级**的策略层。两层独立运作：

```
应用级：PermissionSystem → 决定"是否允许"
  │
  ▼
操作系统级：Tauri Sandbox → 决定"能否到达"
  │  即使应用级允许，也不能逃出 workspace 包含检查
  ▼
文件系统
```

---

## 9. 实施计划

### 9.1 分步实施

| 步骤 | 内容                                                                      | 依赖   | 工作量 |
| ---- | ------------------------------------------------------------------------- | ------ | ------ |
| S1   | 定义 Rust 类型（`PermissionDimension` / `AllowanceScope` / `AuditEntry`） | 无     | 低     |
| S2   | 创建 SQLite 表（`permission_audit` / `allowances` / `capabilities`）      | S1     | 低     |
| S3   | 实现 `PermissionEngine` 求值逻辑 + 单元测试                               | S1, S2 | 中     |
| S4   | 在现有审批流程中插入审计旁路（只记录不干预）                              | S3     | 低     |
| S5   | 实现 Allowance CRUD（Rust 命令 + bridge 封装）                            | S3     | 中     |
| S6   | 设置页权限管理 UI                                                         | S5     | 中     |
| S7   | Capability Registry 发现逻辑（MCP / Skill / Agent）                       | S2     | 中     |
| S8   | Capability 面板 UI                                                        | S7     | 中     |
| S9   | 审批卡片增加 scope 选择                                                   | S5     | 低     |
| S10  | 审计日志导出 + 自动清理                                                   | S4     | 低     |

### 9.2 测试策略

| 测试层           | 覆盖                                                         |
| ---------------- | ------------------------------------------------------------ |
| 单元测试（Rust） | 求值算法（所有维度 × 所有 scope × 边界条件）、Allowance CRUD |
| 集成测试         | 完整审批流程（请求 → 求值 → 审计 → 答复）                    |
| 前端测试         | 权限面板渲染、Allowance 增删改、审计日志分页                 |
| 迁移测试         | 旧设置 → 新设置的迁移正确性                                  |

### 9.3 风险

| 风险                                     | 概率 | 影响 | 缓解                                                        |
| ---------------------------------------- | ---- | ---- | ----------------------------------------------------------- |
| 维度爆炸（用户被过多权限选项困扰）       | 中   | 高   | 默认只有 3 个维度可见（文件读/写/命令执行），其余在"高级"中 |
| Allowance 冲突（多条规则匹配）           | 低   | 中   | 优先级硬编码：Deny > Global > Project > Session > Ask       |
| 审计日志膨胀                             | 中   | 低   | 默认 90 天保留 + 可配置；大内容走引用表                     |
| Capability Registry 与现有面板数据不一致 | 中   | 中   | 渐进迁移：Registry 作为只读缓存，现有面板仍为权威源         |

---

## 10. 与现有 ADR 的关系

| ADR                        | 关系                                                                   |
| -------------------------- | ---------------------------------------------------------------------- |
| ADR-0012（审批裁决宿主化） | **扩展而非替换**。路径规则作为文件维度的子求值器保留；宿主裁决原则不变 |
| ADR-0009（CSP）            | 无冲突。网络访问维度是应用级策略，不影响 CSP                           |
| ADR-0003（增量迁移）       | 三步迁移路径符合增量迁移原则                                           |

本设计需要新增 ADR，建议在实施 S1 前完成 ADR 起草。
