# 17. Capability Registry 设计

> 2026-12-20 · 设计方案
> 状态：草案，待 ADR
> 前置研究：[Phase 1 技术对照表](15-phase1-technology-comparison.md)、[OpenHands 深度研究](12-openhands-deep-research.md)§5

---

## 1. 问题

Minds 当前的能力管理散落在多个独立模块中，每个模块有自己的发现、存储和生命周期逻辑：

| 能力类型   | 当前管理位置                          | 发现方式                   | 存储                      |
| ---------- | ------------------------------------- | -------------------------- | ------------------------- |
| MCP Server | `crates/runtime-omp/src/mcp.rs`       | 读 `~/.omp/agent/mcp.json` | JSON 文件（合并写入）     |
| Skill      | `crates/runtime-omp/src/skills.rs`    | `omp skill list --json`    | OMP 管理，Minds 只读      |
| Agent      | `crates/runtime-omp/src/agents.rs`    | 扫描 OMP agent 目录        | Markdown 文件（OMP 管理） |
| Hook       | `crates/runtime/src/hooks.rs`         | 配置文件加载               | 配置值                    |
| Provider   | `crates/runtime-omp/src/providers.rs` | 读 `models.yml`            | YAML 文件（合并写入）     |
| Tool       | OMP 运行时提供                        | 运行时报告                 | 无持久化                  |

**缺失的统一能力：**

- 没有全局的能力清单——用户需要在三个不同的设置页面分别管理 MCP / Skills / Agents
- 没有版本管理——无法检测能力过期或冲突
- 没有依赖检查——一个 Skill 可能需要特定的 MCP Server，但系统不知道
- 没有权限审查——MCP Server 声明的文件系统权限无法与 Hook 的 shell 执行权限统一比较
- 没有信任等级——社区贡献的 MCP Server 与 OMP 内置 Agent 享受同等信任
- 没有使用统计——无法告诉用户"这个 MCP Server 本月消耗了 50K tokens"
- 没有兼容性检测——一个为 OMP v19 编写的 Agent 在 v20 上可能不工作

## 2. 设计原则

1. **统一管理层，不强统一种类。** 不同能力类型的语义差异很大（MCP Server 是进程、Skill 是 Markdown 文件、Agent 是 prompt 定义）。Registry 统一的是管理操作（安装/启用/禁用/更新）和权限框架，而不是把 Skill 硬塞进 MCP Server 的模型里。
2. **OMP 零感知向上。** Registry 对上层（Tauri 命令、React 组件）暴露统一接口。OMP 的 `mcp.json`、`skill list --json` 等细节只出现在 `crates/runtime-omp/` 的适配器层。
3. **只读发现 + 本地增强。** 能力的发现仍由 OMP 负责（Minds 不维护自己的 Skill 文件扫描）。Registry 在发现结果之上叠加本地元数据（信任等级、使用统计、启用状态）。
4. **SQLite 做持久化。** 项目当前没有数据库依赖，但 SQLite 零配置、单文件、嵌入式，适合桌面场景。新增 `crates/registry/` crate 封装。
5. **安全分级。** 每个能力有信任等级和所需权限声明。用户首次安装 untrusted 能力时需要显式确认。

## 3. 能力类型枚举

```rust
// crates/registry/src/types.rs

/// 能力的种类。每种类型有自己的发现方式和生命周期，
/// 但共享统一的管理接口。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityKind {
    /// MCP Server：独立进程，通过 stdio/http/sse 通信
    McpServer,
    /// OMP Skill：Markdown 文件，注入 prompt
    Skill,
    /// OMP Agent：带 frontmatter 的 Markdown 定义
    Agent,
    /// 生命周期 Hook：事件驱动的 shell 脚本
    Hook,
    /// 工作流配方：多步骤编排模板（预留）
    Recipe,
    /// 子 Agent：可被主 Agent spawn 的独立 Agent（预留）
    Subagent,
    /// 模型 Provider：OpenAI/Anthropic 兼容端点
    Provider,
    /// 自定义工具：用户或第三方注册的工具（预留）
    CustomTool,
    /// 浏览器能力：网页自动化、截图（预留）
    BrowserCapability,
    /// 桌面自动化：OS 级 UI 自动化（预留）
    DesktopAutomation,
}
```

**设计决策：为什么用 enum 而不是 trait？**

不同能力类型的具体字段差异太大（MCP Server 有 transport/target，Skill 有 filePath/baseDir，Agent 有 tools/model/spawns）。用 enum 做类型标签 + `CapabilityMeta` 存公共字段 + `CapabilityDetail` enum 存类型特有字段，比强制一个泛型 trait 更实际。trait 适合行为多态，但 Registry 的主要操作是 CRUD + 状态管理，不是行为多态。

## 4. 数据模型

### 4.1 公共元数据

```rust
/// 所有能力类型共享的元数据。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityMeta {
    /// 全局唯一标识。格式：`{kind}:{source}:{name}`
    /// 例如 `mcp:user:filesystem`、`skill:bundled:pdf`、`agent:bundled:reviewer`
    pub id: String,
    pub kind: CapabilityKind,
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: String,
    /// 来源：`bundled` | `user` | `project` | `remote`
    pub source: String,
    pub license: Option<String>,
    /// 依赖的其他能力 ID
    pub dependencies: Vec<String>,
    /// 兼容的运行时版本范围（semver 表达式）
    pub compatible_runtimes: Vec<String>,
    /// 需要的权限
    pub required_permissions: Vec<Permission>,
    /// 安装时间
    pub installed_at: Option<i64>,
    /// 最后更新时间
    pub updated_at: Option<i64>,
}
```

### 4.2 权限模型

```rust
/// 能力所需的权限。统一管理面板用这个做权限审查。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    /// 读取工作区文件
    FileSystemRead,
    /// 写入工作区文件
    FileSystemWrite,
    /// 访问工作区外的文件
    FileSystemFullAccess,
    /// 执行 shell 命令
    ShellExec,
    /// 网络访问
    NetworkAccess,
    /// 环境变量读取（可能含密钥）
    EnvRead,
    /// 环境变量写入
    EnvWrite,
    /// 浏览器自动化
    BrowserAutomation,
    /// 桌面 UI 自动化
    DesktopAutomation,
    /// 进程管理（spawn/kill）
    ProcessManagement,
}
```

### 4.3 信任等级

```rust
/// 能力的信任等级。决定安装时是否需要用户确认。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TrustLevel {
    /// OMP 内置或 Minds 团队维护
    Verified,
    /// 社区贡献，经过基本审查
    Community,
    /// 未经审查或来源不明
    Untrusted,
}

impl TrustLevel {
    /// 安装时是否需要用户显式确认
    pub fn requires_confirmation(self) -> bool {
        matches!(self, Self::Untrusted)
    }
}
```

### 4.4 运行时状态

```rust
/// 能力的运行时状态。与 CapabilityMeta 分开存储——
/// 状态频繁更新，元数据相对稳定。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityStatus {
    pub capability_id: String,
    pub enabled: bool,
    pub install_state: InstallState,
    pub trust_level: TrustLevel,
    /// 累计执行次数
    pub execution_count: u64,
    /// 累计 token 消耗（仅对参与 LLM 调用的能力类型有意义）
    pub total_tokens: i64,
    /// 累计执行时间（毫秒）
    pub total_execution_ms: i64,
    /// 最后一次执行时间
    pub last_used_at: Option<i64>,
    /// 最后一次错误信息
    pub last_error: Option<String>,
    /// 是否有可用更新
    pub update_available: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstallState {
    /// 已发现但未安装（例如远程 Skill 只看到了目录条目）
    Discovered,
    /// 已安装且可用
    Installed,
    /// 安装失败
    InstallFailed,
    /// 已卸载（保留记录用于历史）
    Uninstalled,
}
```

### 4.5 类型特有字段

```rust
/// 每种能力类型独有的字段。用 enum 而非泛型，
/// 因为 SQLite 存储和 UI 序列化都需要动态分发。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum CapabilityDetail {
    McpServer {
        transport: String,
        target: String,
        tools_count: Option<u32>,
    },
    Skill {
        file_path: String,
        base_dir: String,
        hidden: bool,
    },
    Agent {
        tools: Vec<String>,
        model: Vec<String>,
        spawns: Vec<String>,
    },
    Hook {
        event: String,
        matcher: Option<String>,
        command: String,
        timeout_s: u64,
    },
    Provider {
        base_url: String,
        api: String,
        models: Vec<String>,
    },
    /// 预留类型暂时无特有字段
    Recipe {},
    Subagent {},
    CustomTool {},
    BrowserCapability {},
    DesktopAutomation {},
}
```

## 5. SQLite Schema

项目当前没有数据库依赖。新增 `rusqlite`（或 `rusqlite` + `r2d2`）作为 `crates/registry/` 的依赖。数据库文件放在 Minds 的数据目录（与 Tauri `app_data_dir` 一致）。

```sql
-- 能力元数据表
CREATE TABLE IF NOT EXISTS capabilities (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN (
                    'mcp-server', 'skill', 'agent', 'hook', 'recipe',
                    'subagent', 'provider', 'custom-tool',
                    'browser-capability', 'desktop-automation')),
    name        TEXT NOT NULL,
    version     TEXT,
    author      TEXT,
    description TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL DEFAULT 'user',
    license     TEXT,
    -- JSON 数组，存储 dependencies / compatible_runtimes / required_permissions
    dependencies        TEXT NOT NULL DEFAULT '[]',
    compatible_runtimes TEXT NOT NULL DEFAULT '[]',
    required_permissions TEXT NOT NULL DEFAULT '[]',
    -- 类型特有字段，JSON 序列化
    detail      TEXT NOT NULL DEFAULT '{}',
    installed_at INTEGER,
    updated_at  INTEGER,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE INDEX IF NOT EXISTS idx_capabilities_kind ON capabilities(kind);
CREATE INDEX IF NOT EXISTS idx_capabilities_source ON capabilities(source);

-- 能力状态表（与元数据分离，更新频率不同）
CREATE TABLE IF NOT EXISTS capability_status (
    capability_id   TEXT PRIMARY KEY REFERENCES capabilities(id) ON DELETE CASCADE,
    enabled         INTEGER NOT NULL DEFAULT 1,
    install_state   TEXT NOT NULL DEFAULT 'installed'
                    CHECK (install_state IN (
                        'discovered', 'installed', 'install-failed', 'uninstalled')),
    trust_level     TEXT NOT NULL DEFAULT 'community'
                    CHECK (trust_level IN ('verified', 'community', 'untrusted')),
    execution_count INTEGER NOT NULL DEFAULT 0,
    total_tokens    INTEGER NOT NULL DEFAULT 0,
    total_execution_ms INTEGER NOT NULL DEFAULT 0,
    last_used_at    INTEGER,
    last_error      TEXT,
    update_available TEXT
);

-- 能力执行日志（可选，用于审计和统计）
CREATE TABLE IF NOT EXISTS capability_events (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    capability_id   TEXT NOT NULL REFERENCES capabilities(id) ON DELETE CASCADE,
    event_type      TEXT NOT NULL,  -- 'executed' | 'error' | 'enabled' | 'disabled' | 'updated'
    timestamp       INTEGER NOT NULL DEFAULT (unixepoch()),
    duration_ms     INTEGER,
    tokens_used     INTEGER,
    detail          TEXT            -- JSON，事件特有数据
);

CREATE INDEX IF NOT EXISTS idx_capability_events_cap
    ON capability_events(capability_id, timestamp DESC);
```

**设计决策：为什么元数据和状态分两张表？**

- 元数据（名称、版本、描述）在发现/刷新时批量更新
- 状态（执行计数、最后错误）在每次执行后更新
- 分离后，状态更新不需要锁元数据行，减少写冲突

**设计决策：为什么用 JSON 列而不是关联表？**

`dependencies`、`required_permissions` 等字段是简单字符串列表。用 JSON 列（SQLite 的 `json_array` / `json_each`）比建关联表更简单，查询需求也不需要关系代数——UI 只按 capability_id 查全部字段。如果后续需要"查找所有需要 FileSystemWrite 权限的能力"，`json_each` 足够。

## 6. Registry API

```rust
// crates/registry/src/lib.rs

pub struct Registry {
    db: rusqlite::Connection,
}

impl Registry {
    /// 打开或创建数据库。path 通常是 `<app_data_dir>/registry.db`。
    pub fn open(path: &Path) -> Result<Self, RegistryError>;

    // ── 发现与同步 ──

    /// 从各来源发现能力并同步到数据库。
    /// 新增的插入，已有的更新元数据，已不存在的标记为 Uninstalled。
    /// 这是启动时和手动刷新时调用的入口。
    pub fn sync_all(&self, sources: &DiscoverySources) -> Result<SyncReport, RegistryError>;

    /// 只同步特定类型的能力。
    pub fn sync_kind(&self, kind: CapabilityKind, source: &dyn CapabilityDiscovery)
        -> Result<SyncReport, RegistryError>;

    // ── 查询 ──

    /// 列出所有能力，可选按 kind / source / enabled / trust_level 过滤。
    pub fn list(&self, filter: CapabilityFilter) -> Result<Vec<CapabilityEntry>, RegistryError>;

    /// 按 ID 查询单个能力的完整信息。
    pub fn get(&self, id: &str) -> Result<Option<CapabilityEntry>, RegistryError>;

    /// 全文搜索（名称 + 描述）。
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<CapabilityEntry>, RegistryError>;

    // ── 管理操作 ──

    /// 启用/禁用一个能力。
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), RegistryError>;

    /// 设置信任等级。
    pub fn set_trust_level(&self, id: &str, level: TrustLevel) -> Result<(), RegistryError>;

    /// 记录一次执行（更新统计计数器）。
    pub fn record_execution(&self, id: &str, duration_ms: u64, tokens: u64, error: Option<&str>)
        -> Result<(), RegistryError>;

    // ── 依赖与兼容性 ──

    /// 检查一个能力的所有依赖是否满足。
    pub fn check_dependencies(&self, id: &str) -> Result<DependencyReport, RegistryError>;

    /// 检查能力与当前运行时版本的兼容性。
    pub fn check_compatibility(&self, id: &str, runtime_version: &str)
        -> Result<CompatibilityReport, RegistryError>;

    // ── 权限审查 ──

    /// 列出能力所需的全部权限（含依赖传递）。
    pub fn effective_permissions(&self, id: &str) -> Result<Vec<Permission>, RegistryError>;
}
```

### 6.1 发现源适配

```rust
/// 聚合发现源。Tauri 启动时构造。
pub struct DiscoverySources {
    pub mcp: Box<dyn McpDiscovery>,
    pub skills: Box<dyn SkillDiscovery>,
    pub agents: Box<dyn AgentDiscovery>,
    pub hooks: Vec<HookSpec>,
    pub providers: Box<dyn ProviderDiscovery>,
}

/// 每种能力类型实现自己的发现逻辑。
/// 这些 trait 的实现在 crates/runtime-omp/ 中，
/// 复用已有的 mcp.rs / skills.rs / agents.rs 逻辑。
pub trait CapabilityDiscovery: Send + Sync {
    fn discover(&self) -> Result<Vec<CapabilityMeta>, DiscoveryError>;
}

// 示例：MCP 发现的适配器
// crates/runtime-omp/src/mcp.rs 中实现
impl CapabilityDiscovery for McpDiscoveryAdapter {
    fn discover(&self) -> Result<Vec<CapabilityMeta>, DiscoveryError> {
        // 复用已有的 mcp::snapshot() 逻辑
        let snapshot = mcp::snapshot().map_err(|e| DiscoveryError(e.to_string()))?;
        Ok(snapshot.servers.into_iter().map(|s| CapabilityMeta {
            id: format!("mcp:user:{}", s.name),
            kind: CapabilityKind::McpServer,
            name: s.name,
            // ... 映射字段
        }).collect())
    }
}
```

### 6.2 管理操作与现有模块的桥接

Registry 的管理操作需要回写到实际存储。这是关键的桥接层：

```rust
/// 管理操作的回写接口。
/// Registry 本身只管 SQLite 记录；实际的文件/配置变更通过这些 trait 回写。
pub trait CapabilityMutator: Send + Sync {
    fn enable(&self, id: &str, enabled: bool) -> Result<(), MutatorError>;
    fn uninstall(&self, id: &str) -> Result<(), MutatorError>;
    fn update(&self, id: &str, target_version: &str) -> Result<(), MutatorError>;
}

// MCP 的回写实现：复用 mcp::set_enabled / mcp::remove
impl CapabilityMutator for McpMutator {
    fn enable(&self, id: &str, enabled: bool) -> Result<(), MutatorError> {
        // id 格式：mcp:user:filesystem → 提取 "filesystem"
        let name = extract_name(id)?;
        mcp::set_enabled(&name, enabled).map_err(|e| MutatorError(e.to_string()))?;
        Ok(())
    }
    // ...
}
```

**关键设计：Registry 是状态的事实来源（source of truth for status），但实际配置仍由 OMP 管理。** Registry 的 `set_enabled` 同时更新 SQLite 和通过 Mutator 回写 OMP 配置。如果回写失败，SQLite 的变更回滚。

## 7. Crate 结构

新增 `crates/registry/` crate：

```
crates/registry/
├── Cargo.toml          # 依赖：rusqlite, serde, serde_json, thiserror
├── src/
│   ├── lib.rs          # Registry struct + 公共 API
│   ├── types.rs        # CapabilityKind, CapabilityMeta, Permission, TrustLevel 等
│   ├── schema.rs       # SQLite schema 迁移（建表语句 + 版本号）
│   ├── sync.rs         # 发现同步逻辑（sync_all / sync_kind）
│   ├── query.rs        # 查询与过滤
│   ├── mutations.rs    # 管理操作 + Mutator trait
│   ├── permissions.rs  # 权限审查与依赖传递
│   └── error.rs        # RegistryError, DiscoveryError, MutatorError
```

依赖方向：

```
apps/desktop/src-tauri → crates/registry
crates/registry → (无 minds 内部依赖，仅 rusqlite + serde)
crates/runtime-omp → (不依赖 registry；通过 trait 被 registry 调用)
```

**为什么 `crates/registry` 不依赖 `crates/runtime-omp`？**

依赖方向规则（AGENTS.md §1）：`crates/*` 之间可以有依赖，但 registry 通过 trait 抽象发现源，不直接引用 OMP 类型。`crates/runtime-omp/` 提供 trait 实现，在 `apps/desktop/src-tauri/` 的装配层注入。这样 registry crate 可以独立测试（用 mock discovery），也为未来支持非 OMP 运行时留了空间。

## 8. Tauri 命令层

新增 `apps/desktop/src-tauri/src/commands/registry.rs`：

```rust
// 薄适配层，无业务逻辑（AGENTS.md: commands 只做映射）

#[tauri::command]
pub async fn registry_list(
    state: State<'_, RegistryState>,
    filter: Option<CapabilityFilterInput>,
) -> Result<Vec<CapabilityEntryRpc>, RegistryRpcError>;

#[tauri::command]
pub async fn registry_get(
    state: State<'_, RegistryState>,
    id: String,
) -> Result<Option<CapabilityEntryRpc>, RegistryRpcError>;

#[tauri::command]
pub async fn registry_search(
    state: State<'_, RegistryState>,
    query: String,
    limit: Option<u32>,
) -> Result<Vec<CapabilityEntryRpc>, RegistryRpcError>;

#[tauri::command]
pub async fn registry_set_enabled(
    state: State<'_, RegistryState>,
    id: String,
    enabled: bool,
) -> Result<(), RegistryRpcError>;

#[tauri::command]
pub async fn registry_set_trust_level(
    state: State<'_, RegistryState>,
    id: String,
    level: String,
) -> Result<(), RegistryRpcError>;

#[tauri::command]
pub async fn registry_check_dependencies(
    state: State<'_, RegistryState>,
    id: String,
) -> Result<DependencyReportRpc, RegistryRpcError>;

#[tauri::command]
pub async fn registry_sync(
    state: State<'_, RegistryState>,
) -> Result<SyncReportRpc, RegistryRpcError>;
```

## 9. UI 设计

### 9.1 统一管理面板

替换当前分散的 MCP / Skills / Agents 设置页面，新增统一的能力管理面板：

```
设置 > 能力管理（Capabilities）
┌─────────────────────────────────────────────────────────┐
│ [全部] [MCP] [Skills] [Agents] [Hooks] [Providers]     │  ← 按 kind 过滤
│ 搜索：[________________________]                        │
├─────────────────────────────────────────────────────────┤
│                                                         │
│  ┌─ MCP Server ─────────────────────────────────────┐   │
│  │ filesystem                        [已启用] ● 已验证 │   │
│  │ 文件系统访问 · v1.2.0 · 12 个工具                   │   │
│  │ 权限：文件读写 · Shell 执行                         │   │
│  │ 本月使用：1,234 次 · 45K tokens                    │   │
│  │ [配置] [禁用] [详情]                                │   │
│  └───────────────────────────────────────────────────┘   │
│                                                         │
│  ┌─ Skill ───────────────────────────────────────────┐  │
│  │ pdf                              [已启用] ● 已验证  │  │
│  │ PDF 文件处理 · 来源：bundled                        │  │
│  │ [禁用] [详情]                                       │  │
│  └───────────────────────────────────────────────────┘  │
│                                                         │
│  ┌─ Agent ───────────────────────────────────────────┐  │
│  │ reviewer                         [已启用] ● 已验证  │  │
│  │ 代码审查与质量 · 工具：read, bash                    │  │
│  │ [禁用] [详情]                                       │  │
│  └───────────────────────────────────────────────────┘  │
│                                                         │
└─────────────────────────────────────────────────────────┘
```

### 9.2 详情面板

点击"详情"展开侧边面板：

```
┌─ 能力详情 ────────────────────────────────┐
│ filesystem                                │
│ MCP Server · v1.2.0 · 已验证              │
│                                           │
│ 基本信息                                   │
│   作者：Anthropic                          │
│   许可证：MIT                              │
│   来源：~/.omp/agent/mcp.json             │
│   安装时间：2026-11-15                     │
│                                           │
│ 权限                                      │
│   ☑ 文件系统读写                           │
│   ☑ Shell 执行                            │
│   ☐ 网络访问                              │
│                                           │
│ 依赖                                      │
│   无依赖                                   │
│                                           │
│ 使用统计                                   │
│   总执行：12,345 次                        │
│   Token 消耗：1.2M                        │
│   平均耗时：230ms                          │
│   最后使用：2 分钟前                        │
│                                           │
│ 执行日志（最近 10 条）                      │
│   12:03:45  ✓  成功  180ms                │
│   12:01:22  ✓  成功  210ms                │
│   11:58:01  ✗  超时  10,000ms             │
│   ...                                     │
│                                           │
│ [配置...]  [禁用]  [卸载]                  │
└───────────────────────────────────────────┘
```

### 9.3 信任与安全提示

首次发现 untrusted 能力时，在面板顶部显示警告条：

```
┌─────────────────────────────────────────────────────────┐
│ ⚠ 发现 2 个未审查的能力。[查看详情]                       │
└─────────────────────────────────────────────────────────┘
```

用户需要显式点击"信任此能力"才能启用 untrusted 能力。

## 10. 迁移路径

从当前的分散管理到统一 Registry 的迁移分三步，每步可独立交付：

### Phase 1：只读聚合（不改变现有逻辑）

**目标：** 在 SQLite 中建立只读镜像，UI 仍调用现有 API，但后台开始同步。

1. 新增 `crates/registry/` crate，含 schema 建表和 `Registry::open`
2. 在 `crates/runtime-omp/` 中为 MCP / Skills / Agents / Providers 各实现 `CapabilityDiscovery` trait
3. 应用启动时调用 `registry.sync_all()`，将发现结果写入 SQLite
4. 现有 Tauri 命令不变——`commands/mcp.rs` 仍调 `mcp::snapshot()`
5. 新增 `commands/registry.rs` 暴露只读查询（list / search / get）
6. UI 新增"能力管理"页面，数据来源是 Registry 的只读查询

**验证标准：** 设置页面能看到与现有 MCP / Skills / Agents 页面完全一致的数据，但来自统一的 SQLite 查询。

### Phase 2：管理操作统一

**目标：** 启用/禁用操作走 Registry，Registry 回写 OMP 配置。

1. 实现 `CapabilityMutator` trait（MCP / Skills / Agents 各一个）
2. `registry.set_enabled()` 同时更新 SQLite 和通过 Mutator 回写
3. UI 的启用/禁用开关改调 `registry_set_enabled`
4. 现有 `commands/mcp.rs` 的 `mcp_set_enabled` 标记为 deprecated，内部转发到 Registry
5. 逐步移除旧的独立命令

**验证标准：** 通过 Registry 禁用一个 MCP Server 后，`~/.omp/agent/mcp.json` 的 `disabledServers` 正确更新。

### Phase 3：增强功能

**目标：** 版本管理、依赖检查、权限审查、使用统计。

1. 实现 `check_dependencies` / `check_compatibility` / `effective_permissions`
2. 在 `crates/runtime/src/hooks.rs` 的执行路径中埋点，调用 `registry.record_execution`
3. 在 `crates/runtime-omp/src/translate.rs` 中为 tool call 埋点
4. UI 显示使用统计和权限审查面板
5. 信任等级管理 UI

## 11. 与现有架构的对齐

| AGENTS.md 规则               | 本设计如何遵守                                                                                                                            |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| OMP 只走官方接口             | Registry 通过 `CapabilityDiscovery` trait 读 OMP 数据，通过 `CapabilityMutator` 调 `omp config` 写配置。不修改 OMP 内部。                 |
| UI 与 packages 对 OMP 零感知 | UI 只看到 `CapabilityEntry`，不知道 MCP 来自 `mcp.json`、Skill 来自 `omp skill list`。                                                    |
| 不破坏用户的 OMP             | Registry 的 SQLite 是 Minds 自己的数据，不写 `~/.omp` 下的任何文件。回写通过 Mutator 走 OMP 官方接口。                                    |
| 依赖方向                     | `apps/desktop` → `crates/registry` → (无 minds 内部依赖)。`crates/runtime-omp` 提供 trait 实现，在装配层注入。                            |
| 不写 any                     | Registry API 全部强类型。SQLite 读出的 JSON 列通过 serde 反序列化为具体类型。                                                             |
| 不从零重写成熟逻辑           | MCP 发现复用 `mcp::snapshot()`，Skill 发现复用 `skills::snapshot()`，Agent 发现复用 `agents::discover()`。Registry 是聚合层，不是替代层。 |

## 12. 开放问题

1. **远程能力市场：** 是否需要支持从远程市场安装能力？当前设计预留了 `source: "remote"` 和 `InstallState::Discovered`，但没有实现下载/安装逻辑。建议 Phase 3 之后再考虑。

2. **能力版本冲突：** 如果两个 MCP Server 提供同名工具怎么办？当前 OMP 的行为是都加载，工具名冲突时由用户区分。Registry 可以检测并警告，但不改变 OMP 的行为。

3. **Recipe / Subagent 等预留类型：** 这些类型的语义尚未定义。预留 enum variant 是为了避免后续加类型时改 SQLite schema。如果确定不需要，可以在 Phase 1 实现时去掉。

4. **数据库迁移策略：** 当前 schema 版本 1。后续字段变更需要迁移机制。建议用简单的版本号 + 增量 SQL（`schema.rs` 中维护 `LATEST_VERSION` 和 `migrations: &[(version, sql)]`）。

5. **并发：** SQLite 的写锁在高频 `record_execution` 调用下可能成为瓶颈。如果实测有问题，可以改为 WAL 模式 + 批量写入（每 5 秒刷一次内存计数器到磁盘）。
