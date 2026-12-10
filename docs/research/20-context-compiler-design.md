# Context Compiler 与 Memory 设计

> 状态：设计草案，Phase 2–3 落地时修订。代码片段为示意，不是最终签名。
> 前置阅读：[架构总览](../architecture/README.md) · [Runtime Adapter](../architecture/runtime-adapter.md) · [可吸收机制](07-mechanisms-to-adopt.md) §A/B · [系统提示词优化](09-system-prompt-optimization.md)

---

## 1. 现状与动机

### 1.1 现状

| 能力           | 状态                                  |
| -------------- | ------------------------------------- |
| 系统提示词     | ✅ OMP `SYSTEM_TEMPLATE.md`，单层注入 |
| 会话消息       | ✅ OMP JSONL 持久化                   |
| Repo Map       | ❌ 无                                 |
| AST / 符号索引 | ❌ 无                                 |
| 上下文压缩     | ❌ 仅 OMP 内部 compaction             |
| 项目级记忆     | ❌ 无                                 |
| 用户级记忆     | ❌ 无                                 |
| Agent 经验     | ❌ 无                                 |
| 语义检索       | ❌ 无                                 |
| 上下文可视化   | ❌ 无                                 |

### 1.2 动机

参考 Letta（MemGPT）、Aider（repo map）、tree-sitter / ast-grep（符号提取）、LLMLingua（压缩），现代 Agent 系统需要：

- **分层上下文**：不同来源、不同优先级的信息按需组装；
- **仓库感知**：理解代码结构而非盲目搜索；
- **记忆系统**：跨会话学习，避免重复犯错；
- **上下文预算**：在有限的窗口内最大化信息密度。

### 1.3 设计原则

1. **分层优先，全量兜底。** 上下文按层组装，每层有预算；超出预算时按优先级裁剪，而非截断最后一条消息。
2. **压缩必须可逆。** 任何被压缩的内容都能回查到原文（[07](07-mechanisms-to-adopt.md) B13）。
3. **记忆以 Markdown 为主，索引为辅。** 用户要能检查和编辑 Agent 的记忆（[07](07-mechanisms-to-adopt.md) B12）。
4. **Repo Map 是渐进增强。** 没有 tree-sitter 时退化为文件树；没有 git 时退化为静态快照。
5. **上下文面板是用户信任的基础。** 用户必须能看到当前上下文里有什么、为什么在里面。

---

## 2. 架构总览

```
┌─────────────────────────────────────────────────────────────┐
│  渲染层                                                      │
│  上下文面板 · 记忆管理 · Repo Map 视图                        │
├─────────────────────────────────────────────────────────────┤
│  crates/context-compiler                                     │
│                                                              │
│  ┌────────────┐  ┌────────────┐  ┌──────────────────────┐  │
│  │ ContextLayer │  │ RepoMap    │  │ MemoryStore          │  │
│  │ 六层组装     │  │ 符号索引   │  │ 短/中/长期记忆       │  │
│  └─────┬──────┘  └─────┬──────┘  └──────────┬───────────┘  │
│        │               │                     │               │
│  ┌─────▼───────────────▼─────────────────────▼───────────┐  │
│  │           CompilationPipeline                          │  │
│  │  收集 → 评分 → 压缩 → 装配 → 预算裁剪 → 输出          │  │
│  └─────────────────────────┬─────────────────────────────┘  │
│                            │                                 │
│  ┌─────────────────────────▼─────────────────────────────┐  │
│  │           SQLite + 文件缓存                             │  │
│  │  memory 表 · repo_map_cache · session_index(FTS5)      │  │
│  └───────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
         │
         │ CompiledContext（系统提示词 + 上下文注入）
         ▼
┌──────────────────────────────────────────────────────────────┐
│  crates/runtime / crates/runtime-omp                          │
│  → OMP prompt（经 Adapter 事件归一后送入会话）                 │
└──────────────────────────────────────────────────────────────┘
```

---

## 3. 上下文分层

### 3.1 六层模型

上下文按优先级从高到低排列。每层有独立的 token 预算，装配时从高优先级开始填充，低优先级层在预算耗尽时被裁剪。

| 优先级 | 层                   | 内容                                   | 生命周期    | 预算占比 |
| ------ | -------------------- | -------------------------------------- | ----------- | -------- |
| 1      | **System**           | 人格、核心指令、反谄媚规则、语言偏好   | 永久不变    | ~10%     |
| 2      | **Runtime**          | 可用工具列表、当前模型信息、能力标记   | 会话内稳定  | ~5%      |
| 3      | **Session**          | 当前对话消息、工具调用与结果           | 会话内      | ~50%     |
| 4      | **Project**          | Repo Map、活跃文件、最近变更、相关文件 | 项目级      | ~20%     |
| 5      | **User**             | 用户偏好、历史决策、长期记忆           | 用户级      | ~10%     |
| 6      | **Agent Experience** | 学到的模式、成功方法、常见错误         | 项目/用户级 | ~5%      |

### 3.2 Rust 类型定义

```rust
// ──────────────────────────────────────────────
// 上下文层
// ──────────────────────────────────────────────

/// 上下文层的标识
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContextLayerKind {
    System,          // 优先级最高
    Runtime,
    Session,
    Project,
    User,
    AgentExperience, // 优先级最低
}

/// 单个上下文片段
#[derive(Debug, Clone)]
pub struct ContextFragment {
    pub id: FragmentId,
    pub layer: ContextLayerKind,
    pub kind: FragmentKind,
    pub content: String,              // Markdown 格式
    pub token_count: u32,             // 预估 token 数
    pub relevance_score: f64,         // 0.0–1.0，与当前任务的相关度
    pub pinned: bool,                 // 用户手动固定（不参与裁剪）
    pub source: FragmentSource,       // 来源追踪
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub enum FragmentKind {
    // System
    Personality,
    CoreInstructions,
    AntiSycophancy,

    // Runtime
    ToolDescriptions,
    ModelInfo,
    CapabilityFlags,

    // Session
    ConversationHistory,
    ToolCallResult,
    CompactedSummary,

    // Project
    RepoMap,
    FileContent { path: PathBuf },
    RecentChanges,
    GitDiff,

    // User
    UserPreferences,
    UserMemory(Vec<String>),          // 命中的记忆标签

    // Agent Experience
    LearnedPattern { pattern_id: String },
    SuccessfulApproach { task_hash: String },
    CommonMistake { mistake_id: String },
}

#[derive(Debug, Clone)]
pub enum FragmentSource {
    Static,                           // 编译时已知（人格、指令）
    OmpRuntime,                       // 来自 OMP（工具列表）
    ConversationStore,                // 来自会话
    RepoMapEngine,                    // 来自 Repo Map
    MemoryStore,                      // 来自记忆系统
    UserPin,                          // 用户手动固定
    AutoInjected,                     // 系统自动注入
}

/// 编译后的上下文（最终输出）
#[derive(Debug, Clone)]
pub struct CompiledContext {
    pub system_prompt: String,        // 合并后的系统提示词
    pub context_injections: Vec<ContextFragment>, // 按优先级排序的注入片段
    pub total_tokens: u32,            // 总 token 数
    pub layer_budgets: HashMap<ContextLayerKind, LayerBudget>,
    pub omitted: Vec<OmittedFragment>, // 被裁剪掉的片段（可审计）
}

#[derive(Debug, Clone)]
pub struct LayerBudget {
    pub layer: ContextLayerKind,
    pub allocated_tokens: u32,
    pub used_tokens: u32,
    pub fragments_included: usize,
    pub fragments_omitted: usize,
}

#[derive(Debug, Clone)]
pub struct OmittedFragment {
    pub fragment_id: FragmentId,
    pub kind: FragmentKind,
    pub reason: OmitReason,
    pub original_tokens: u32,
}

#[derive(Debug, Clone)]
pub enum OmitReason {
    BudgetExhausted,                  // 预算用完
    LowRelevance,                     // 相关度太低
    Duplicate,                        // 与其他片段重复
    Compressed,                       // 被压缩（指向压缩后的片段）
}
```

---

## 4. Repo Map

### 4.1 设计目标

参考 Aider 的 `repomap.py`，用最小成本给出仓库形状：

- 文件树 + 符号（函数、类、结构体）提取；
- 重要性评分（基于编辑频率、引用关系、对话上下文）；
- 紧凑表示，适配上下文窗口。

### 4.2 数据模型

```rust
/// Repo Map 的顶层结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMap {
    pub root: PathBuf,
    pub entries: Vec<RepoMapEntry>,
    pub generated_at: DateTime<Utc>,
    pub total_symbols: usize,
    pub total_tokens: u32,            // 紧凑表示的 token 估算
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMapEntry {
    pub path: PathBuf,
    pub relative_path: String,        // 相对于项目根
    pub language: Option<String>,     // 从文件扩展名推断
    pub symbols: Vec<SymbolInfo>,
    pub importance_score: f64,        // 0.0–1.0
    pub last_modified: DateTime<Utc>,
    pub token_cost: u32,              // 此行在紧凑表示中的 token 数
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: SymbolKind,             // Function, Class, Struct, Enum, Trait, Module...
    pub line_start: u32,
    pub line_end: u32,
    pub signature: Option<String>,    // 函数签名（不含函数体）
    pub references: Vec<String>,      // 被引用的其他符号名
    pub is_definition: bool,          // 是定义处还是引用处
    pub importance_score: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Struct,
    Enum,
    Trait,
    Interface,
    Module,
    Constant,
    TypeAlias,
    Macro,
    Other,
}
```

### 4.3 符号提取策略

分三级降级：

| 级别 | 方法                 | 精度 | 速度 | 依赖                         |
| ---- | -------------------- | ---- | ---- | ---------------------------- |
| L1   | tree-sitter 精确解析 | 高   | 快   | tree-sitter + 各语言 grammar |
| L2   | ast-grep 模式匹配    | 中   | 快   | ast-grep                     |
| L3   | 正则启发式           | 低   | 最快 | 无外部依赖                   |

```rust
/// 符号提取器 trait
pub trait SymbolExtractor: Send + Sync {
    fn extract(&self, file_path: &Path, content: &str) -> Result<Vec<SymbolInfo>>;
    fn supported_languages(&self) -> &[&str];
}

/// L1: tree-sitter 提取器
pub struct TreeSitterExtractor {
    // tree-sitter parser 池（按语言缓存）
}

impl SymbolExtractor for TreeSitterExtractor {
    fn extract(&self, file_path: &Path, content: &str) -> Result<Vec<SymbolInfo>> {
        let lang = detect_language(file_path)?;
        let parser = self.get_parser(lang)?;
        let tree = parser.parse(content, None)?;
        let root = tree.root_node();

        // 遍历 AST，提取定义级符号
        let mut symbols = Vec::new();
        walk_definitions(root, content, &mut symbols);
        Ok(symbols)
    }

    fn supported_languages(&self) -> &[&str] {
        &["rust", "typescript", "javascript", "python", "go", "java", "c", "cpp"]
    }
}

/// L3: 正则回退提取器
pub struct RegexExtractor;

impl SymbolExtractor for RegexExtractor {
    fn extract(&self, file_path: &Path, content: &str) -> Result<Vec<SymbolInfo>> {
        let lang = detect_language(file_path)?;
        let patterns = get_patterns(lang);  // 每种语言一组正则

        let mut symbols = Vec::new();
        for (pattern, kind) in patterns {
            for cap in pattern.captures_iter(content) {
                symbols.push(SymbolInfo {
                    name: cap["name"].to_string(),
                    kind,
                    line_start: line_number(content, cap.get(0).unwrap().start()),
                    line_end: line_number(content, cap.get(0).unwrap().end()),
                    signature: Some(cap[0].to_string()),
                    references: vec![],
                    is_definition: true,
                    importance_score: 0.5,  // 正则提取的默认分
                });
            }
        }
        Ok(symbols)
    }

    fn supported_languages(&self) -> &[&str] {
        &["rust", "typescript", "javascript", "python", "go"]
    }
}
```

### 4.4 重要性评分

参考 Aider 的个性化 PageRank 方法，五个权重因子：

```rust
/// 计算文件/符号的重要性分数
fn compute_importance(
    entry: &RepoMapEntry,
    context: &ScoringContext,
) -> f64 {
    let mut score = 0.0;

    // 因子 1：被其他文件引用的次数（定义处得分）
    let ref_count = count_references(entry, context.all_entries);
    score += ref_count as f64 * 10.0 * REFERENCE_WEIGHT;

    // 因子 2：名称像标识符（短名称更可能是核心 API）
    let name_factor = if entry.symbols.iter().any(|s| s.name.len() < 20) {
        IDENTIFIER_WEIGHT
    } else {
        0.0
    };
    score += name_factor;

    // 因子 3：私有/内部符号降权
    let private_penalty = entry.symbols.iter()
        .filter(|s| is_private(s))
        .count() as f64 * PRIVATE_WEIGHT;
    score -= private_penalty;

    // 因子 4：最近编辑时间（git log / 文件系统 mtime）
    let recency = recency_score(entry.last_modified, context.now);
    score += recency * RECENCY_WEIGHT;

    // 因子 5：在当前对话中被提及
    let chat_mentions = count_chat_mentions(entry, context.conversation);
    score += chat_mentions as f64 * CHAT_MENTION_WEIGHT;

    // 归一化到 0.0–1.0
    normalize_score(score)
}

// Aider 原始系数（可配置）
const REFERENCE_WEIGHT: f64 = 1.0;
const IDENTIFIER_WEIGHT: f64 = 0.5;
const PRIVATE_WEIGHT: f64 = 0.1;
const RECENCY_WEIGHT: f64 = 2.0;
const CHAT_MENTION_WEIGHT: f64 = 50.0;  // 对话中提到的权重最高
```

### 4.5 紧凑表示

Repo Map 在上下文中的表示参考 Aider 的 tag-lisp 格式，但简化为 Markdown：

```
## Repo Map (src/ — 42 files, 156 symbols)

### crates/runtime/src/
- **adapter.rs** — `RuntimeAdapter` trait, `RuntimeDescriptor`, `HostCommand`, `RuntimeEvent`
- **supervisor.rs** — `Supervisor::process_ready()`, `process_exited()`, `RestartAfter`
- **pump.rs** — `EventPump::run()`, batch merge, backpressure
- **slots.rs** — `SessionManager`, `SlotError::Occupied`

### crates/runtime-omp/src/
- **lib.rs** — `OmpRuntimeAdapter`, event normalization
- **classify.rs** — `classify_ui_request()`, `ApprovalRequest`, `Confidence`

### apps/desktop/src/features/
- **conversation/** — store, message list, tool call rendering
- **settings/** — model config, provider management
```

token 估算：每行约 15–25 tokens，整个 Repo Map 控制在 2000–4000 tokens。

### 4.6 Repo Map 缓存

```rust
/// Repo Map 缓存策略
pub struct RepoMapCache {
    db: SqliteConnection,
    root: PathBuf,
}

impl RepoMapCache {
    /// 检查缓存是否有效
    fn is_valid(&self, path: &Path) -> bool {
        // 比较文件的 mtime 与缓存时间
        if let Some(cached) = self.get_cached(path) {
            let current_mtime = file_mtime(path);
            cached.indexed_at >= current_mtime
        } else {
            false
        }
    }

    /// 增量更新：只重新索引变更的文件
    fn update_incremental(&mut self, changed_paths: &[PathBuf]) -> Result<()> {
        for path in changed_paths {
            if self.is_valid(path) {
                continue;
            }
            let content = fs::read_to_string(path)?;
            let symbols = self.extractor.extract(path, &content)?;
            self.upsert(path, &symbols)?;
        }
        Ok(())
    }
}
```

SQLite 缓存表：

```sql
-- Repo Map 文件级缓存
CREATE TABLE repo_map_files (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    project_root    TEXT NOT NULL,
    relative_path   TEXT NOT NULL,
    language        TEXT,
    content_hash    TEXT NOT NULL,        -- sha256 of file content
    symbols_json    TEXT NOT NULL,        -- Vec<SymbolInfo> 序列化
    importance_score REAL NOT NULL DEFAULT 0.5,
    indexed_at      TEXT NOT NULL DEFAULT (datetime('now')),

    UNIQUE(project_root, relative_path)
);

CREATE INDEX idx_repo_map_project ON repo_map_files(project_root);
CREATE INDEX idx_repo_map_importance ON repo_map_files(importance_score DESC);

-- Repo Map 符号级索引（用于快速查找引用关系）
CREATE TABLE repo_map_symbols (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    file_id         INTEGER NOT NULL REFERENCES repo_map_files(id),
    name            TEXT NOT NULL,
    kind            TEXT NOT NULL,
    line_start      INTEGER NOT NULL,
    line_end        INTEGER NOT NULL,
    signature       TEXT,
    is_definition   INTEGER NOT NULL DEFAULT 1,

    UNIQUE(file_id, name, line_start)
);

CREATE INDEX idx_repo_map_symbols_name ON repo_map_symbols(name);
CREATE FTS5 INDEX idx_repo_map_symbols_fts ON repo_map_symbols(name, signature);
```

---

## 5. 记忆系统

### 5.1 三层模型

| 层       | 作用域   | 内容                                   | 生命周期       | 存储              |
| -------- | -------- | -------------------------------------- | -------------- | ----------------- |
| **短期** | 当前会话 | 对话消息、工具调用、临时上下文         | 会话结束即清   | OMP JSONL（已有） |
| **中期** | 项目级   | 文件模式、常见错误、成功方法、项目约定 | 项目存在即有效 | SQLite            |
| **长期** | 用户级   | 偏好、学到的事实、工作习惯             | 永久           | SQLite            |

### 5.2 数据模型

```rust
// ──────────────────────────────────────────────
// 记忆条目
// ──────────────────────────────────────────────

/// 单条记忆
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: MemoryId,
    pub scope: MemoryScope,
    pub layer: MemoryLayer,
    pub kind: MemoryKind,

    // 内容
    pub title: String,                  // 简短标题（用于目录视图）
    pub content: String,                // Markdown 正文
    pub abstract_text: Option<String>,  // 压缩摘要（用于注入上下文）

    // 元数据
    pub source: MemorySource,           // 来源
    pub confidence: f64,                // 0.0–1.0，来源可靠性 + 验证次数
    pub tags: Vec<String>,              // 标签（用于检索）
    pub access_count: u32,              // 被检索命中的次数
    pub last_accessed: DateTime<Utc>,

    // 时间
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>, // None = 永不过期
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryScope {
    Global,                             // 用户级（跨项目）
    Project(PathBuf),                   // 项目级（绑定到特定项目路径）
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryLayer {
    ShortTerm,                          // 当前会话（已在 OMP JSONL，此处不存）
    MediumTerm,                         // 项目级
    LongTerm,                           // 用户级
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum MemoryKind {
    // 中期记忆
    FilePattern {                       // 项目中反复出现的文件模式
        path_pattern: String,
        description: String,
    },
    CommonError {                       // 项目中常见的错误与修复方法
        error_pattern: String,
        fix_description: String,
        occurrence_count: u32,
    },
    SuccessfulApproach {                // 成功解决问题的方法
        task_description: String,
        approach: String,
        session_id: Option<String>,     // 来源会话
    },
    ProjectConvention {                 // 项目约定（命名、结构、风格）
        convention_type: String,
        description: String,
        examples: Vec<String>,
    },

    // 长期记忆
    UserPreference {                    // 用户偏好
        category: String,               // "coding_style", "communication", "tools"...
        preference: String,
    },
    LearnedFact {                       // 学到的事实
        domain: String,
        fact: String,
        evidence: Option<String>,
    },
    WorkflowPattern {                   // 工作流模式
        trigger: String,                // 什么时候用
        workflow: String,               // 怎么做
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MemorySource {
    ExplicitUser,                       // 用户明确告诉 Agent 的
    AgentInferred,                      // Agent 从对话中推断的
    SessionSummary,                     // 会话结束时自动总结的
    Imported(String),                   // 从外部导入的（如 AGENTS.md）
}

// ──────────────────────────────────────────────
// 记忆检索
// ──────────────────────────────────────────────

/// 检索请求
#[derive(Debug, Clone)]
pub struct MemoryQuery {
    pub text: String,                   // 查询文本
    pub scope: MemoryScope,
    pub layer: Option<MemoryLayer>,     // None = 搜索所有层
    pub tags: Vec<String>,              // 标签过滤
    pub max_results: usize,             // 最大返回数
    pub max_tokens: u32,                // token 预算
    pub min_confidence: f64,            // 最低置信度
}

/// 检索结果
#[derive(Debug, Clone)]
pub struct MemorySearchResult {
    pub entry: MemoryEntry,
    pub relevance_score: f64,           // 综合评分
    pub match_type: MatchType,
}

#[derive(Debug, Clone)]
pub enum MatchType {
    FtsMatch { score: f64 },           // FTS5 全文匹配
    TagMatch { matched_tags: Vec<String> },
    RecencyBoost { days_ago: u32 },
    AccessFrequency { count: u32 },
}
```

### 5.3 SQLite Schema

```sql
-- 记忆条目主表
CREATE TABLE memory_entries (
    id              TEXT PRIMARY KEY,           -- UUID
    scope_type      TEXT NOT NULL,              -- "global" | "project"
    scope_path      TEXT,                       -- 项目路径（scope_type = project 时有值）
    layer           TEXT NOT NULL,              -- "medium_term" | "long_term"
    kind_type       TEXT NOT NULL,              -- MemoryKind 的 type 字段
    kind_data       TEXT NOT NULL DEFAULT '{}', -- MemoryKind 其余字段 JSON

    title           TEXT NOT NULL,
    content         TEXT NOT NULL,              -- Markdown 正文
    abstract_text   TEXT,                       -- 压缩摘要

    source          TEXT NOT NULL,              -- MemorySource JSON
    confidence      REAL NOT NULL DEFAULT 0.5,
    tags            TEXT NOT NULL DEFAULT '[]', -- JSON array
    access_count    INTEGER NOT NULL DEFAULT 0,
    last_accessed   TEXT NOT NULL DEFAULT (datetime('now')),

    created_at      TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at      TEXT NOT NULL DEFAULT (datetime('now')),
    expires_at      TEXT
);

CREATE INDEX idx_memory_scope ON memory_entries(scope_type, scope_path);
CREATE INDEX idx_memory_layer ON memory_entries(layer);
CREATE INDEX idx_memory_kind ON memory_entries(kind_type);
CREATE INDEX idx_memory_confidence ON memory_entries(confidence DESC);
CREATE INDEX idx_memory_access ON memory_entries(access_count DESC);

-- FTS5 全文索引（标题 + 内容 + 标签）
CREATE VIRTUAL TABLE memory_fts USING fts5(
    title,
    content,
    tags,
    content='memory_entries',
    content_rowid='rowid',
    tokenize='unicode61'
);

-- FTS 触发器：保持同步
CREATE TRIGGER memory_fts_insert AFTER INSERT ON memory_entries BEGIN
    INSERT INTO memory_fts(rowid, title, content, tags)
    VALUES (new.rowid, new.title, new.content, new.tags);
END;

CREATE TRIGGER memory_fts_update AFTER UPDATE ON memory_entries BEGIN
    DELETE FROM memory_fts WHERE rowid = old.rowid;
    INSERT INTO memory_fts(rowid, title, content, tags)
    VALUES (new.rowid, new.title, new.content, new.tags);
END;

CREATE TRIGGER memory_fts_delete AFTER DELETE ON memory_entries BEGIN
    DELETE FROM memory_fts WHERE rowid = old.rowid;
END;

-- 记忆访问日志（用于分析哪些记忆有用、哪些该清理）
CREATE TABLE memory_access_log (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    memory_id       TEXT NOT NULL REFERENCES memory_entries(id),
    session_id      TEXT,
    query_text      TEXT,
    relevance_score REAL,
    was_used        INTEGER NOT NULL DEFAULT 0, -- 注入上下文后是否被模型引用
    accessed_at     TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_memory_access_log_memory ON memory_access_log(memory_id);
CREATE INDEX idx_memory_access_log_date ON memory_access_log(accessed_at);
```

### 5.4 记忆生命周期

```
创建 → 存储 → 检索 → 注入 → 验证 → 衰减/清理

创建:
  ├── 用户显式输入（"记住：我喜欢 tabs 不是 spaces"）
  ├── Agent 推断（从对话中提取模式）
  ├── 会话总结（会话结束时自动生成）
  └── 外部导入（AGENTS.md、项目文档）

检索:
  ├── FTS5 全文匹配（关键词）
  ├── 标签匹配
  ├── 时间衰减（越新越高）
  └── 访问频率加权（常用记忆优先）

注入:
  ├── 在 CompilationPipeline 的 User 层注入
  ├── 受 token 预算限制
  └── 显示在上下文面板中（用户可见）

验证:
  ├── 记忆被模型使用后，检查输出是否引用了该记忆
  ├── 被引用的记忆 confidence += 0.1
  └── 未被引用的记忆 confidence -= 0.05

衰减:
  ├── 30 天未访问的中期记忆：confidence *= 0.9
  ├── 90 天未访问的中期记忆：标记为 candidates_for_cleanup
  ├── confidence < 0.2 的记忆：自动归档（不删除，但不注入）
  └── 用户可手动恢复归档的记忆
```

### 5.5 会话总结 → 记忆提取

会话结束时（或达到压缩阈值时），自动提取值得保留的信息：

```rust
/// 从会话中提取记忆候选
fn extract_memory_candidates(session: &Session) -> Vec<MemoryCandidate> {
    let mut candidates = Vec::new();

    // 1. 用户显式指令
    for msg in &session.messages:
        if let Some(memories) = extract_explicit_memories(msg):
            // "记住：..." / "以后都..." / "不要..."
            candidates.push(MemoryCandidate {
                kind: MemoryKind::UserPreference { ... },
                source: MemorySource::ExplicitUser,
                confidence: 0.9,  // 用户明确说的，高置信度
            });

    // 2. 成功的解决方案
    if session.ended_successfully():
        let approach = summarize_approach(session);
        candidates.push(MemoryCandidate {
            kind: MemoryKind::SuccessfulApproach { ... },
            source: MemorySource::SessionSummary,
            confidence: 0.6,
        });

    // 3. 反复出现的错误模式
    let error_patterns = detect_error_patterns(session);
    for pattern in error_patterns:
        candidates.push(MemoryCandidate {
            kind: MemoryKind::CommonError { ... },
            source: MemorySource::AgentInferred,
            confidence: 0.5,
        });

    // 4. 项目约定（从工具调用和文件编辑中推断）
    let conventions = detect_conventions(session);
    for conv in conventions:
        candidates.push(MemoryCandidate {
            kind: MemoryKind::ProjectConvention { ... },
            source: MemorySource::AgentInferred,
            confidence: 0.5,
        });

    candidates
}
```

---

## 6. 编译管线

### 6.1 Pipeline 总览

```
┌──────────┐    ┌──────────┐    ┌──────────┐    ┌──────────┐    ┌──────────┐
│ Collect  │ →  │  Score   │ →  │ Compress │ →  │ Assemble │ →  │  Output  │
│ 收集所有 │    │ 评分排序 │    │ 压缩裁剪 │    │ 按层装配 │    │ 输出 +   │
│ 可用片段 │    │          │    │          │    │          │    │ 审计日志 │
└──────────┘    └──────────┘    └──────────┘    └──────────┘    └──────────┘
```

### 6.2 算法

```
fn compile(request: CompilationRequest) -> CompiledContext:
    输入: CompilationRequest {
        session_id: String,
        model_context_window: u32,    // 模型的上下文窗口大小
        user_message: String,         // 当前用户消息（用于相关性评分）
        active_files: Vec<PathBuf>,   // 当前打开/编辑的文件
        conversation_history: Vec<Message>,
    }

    // ─── 阶段 1：收集 ───
    let mut fragments: Vec<ContextFragment> = vec![];

    // L1 System：总是包含
    fragments.extend(collect_system_fragments());

    // L2 Runtime：工具列表、模型信息
    fragments.extend(collect_runtime_fragments(session_id));

    // L3 Session：对话历史
    fragments.extend(collect_session_fragments(
        &request.conversation_history,
        request.model_context_window,
    ));

    // L4 Project：Repo Map + 活跃文件
    fragments.extend(collect_project_fragments(
        &request.active_files,
        &request.user_message,
    ));

    // L5 User：记忆检索
    fragments.extend(collect_user_fragments(
        &request.user_message,
        request.session_id,
    ));

    // L6 Agent Experience：学到的模式
    fragments.extend(collect_experience_fragments(
        &request.user_message,
        request.session_id,
    ));

    // ─── 阶段 2：评分 ───
    for fragment in &mut fragments:
        fragment.relevance_score = score_relevance(
            fragment,
            &request.user_message,
            &request.conversation_history,
        );

    // 按层分组，层内按 relevance_score 降序
    let mut by_layer: HashMap<ContextLayerKind, Vec<ContextFragment>> = group_by_layer(fragments);
    for (_, frags) in &mut by_layer:
        frags.sort_by(|a, b| b.relevance_score.partial_cmp(&a.relevance_score));

    // ─── 阶段 3：预算分配 ───
    let total_budget = request.model_context_window;
    // 为每层分配预算（按优先级比例，但 Session 层弹性最大）
    let budgets = allocate_budgets(total_budget, &by_layer);

    // ─── 阶段 4：装配与裁剪 ───
    let mut assembled: Vec<ContextFragment> = vec![];
    let mut omitted: Vec<OmittedFragment> = vec![];
    let mut layer_budgets: HashMap<ContextLayerKind, LayerBudget> = HashMap::new();

    // 按优先级顺序处理各层
    for layer_kind in [System, Runtime, Session, Project, User, AgentExperience]:
        let frags = by_layer.get(layer_kind).unwrap_or(&vec![]);
        let budget = budgets.get(layer_kind).unwrap_or(0);
        let mut used = 0u32;
        let mut included = 0usize;

        for fragment in frags:
            // 用户固定的片段不受预算限制
            if fragment.pinned:
                used += fragment.token_count;
                assembled.push(fragment.clone());
                included += 1;
                continue;

            if used + fragment.token_count <= budget:
                used += fragment.token_count;
                assembled.push(fragment.clone());
                included += 1;
            else:
                // 尝试压缩
                if let Some(compressed) = try_compress(fragment):
                    if used + compressed.token_count <= budget:
                        used += compressed.token_count;
                        assembled.push(compressed);
                        included += 1;
                        omitted.push(OmittedFragment {
                            fragment_id: fragment.id,
                            kind: fragment.kind.clone(),
                            reason: OmitReason::Compressed,
                            original_tokens: fragment.token_count,
                        });
                        continue;

                omitted.push(OmittedFragment {
                    fragment_id: fragment.id,
                    kind: fragment.kind.clone(),
                    reason: OmitReason::BudgetExhausted,
                    original_tokens: fragment.token_count,
                });

        layer_budgets.insert(layer_kind, LayerBudget {
            layer: layer_kind,
            allocated_tokens: budget,
            used_tokens: used,
            fragments_included: included,
            fragments_omitted: frags.len() - included,
        });

    // ─── 阶段 5：输出 ───
    let system_prompt = build_system_prompt(
        assembled.iter().filter(|f| f.layer == System || f.layer == Runtime),
    );

    let context_injections = assembled.into_iter()
        .filter(|f| f.layer != System && f.layer != Runtime)
        .collect();

    CompiledContext {
        system_prompt,
        context_injections,
        total_tokens: layer_budgets.values().map(|b| b.used_tokens).sum(),
        layer_budgets,
        omitted,
    }
```

### 6.3 相关性评分

```rust
fn score_relevance(
    fragment: &ContextFragment,
    user_message: &str,
    history: &[Message],
) -> f64 {
    let mut score = 0.0;

    // 1. 关键词重叠（BM25 简化版）
    let msg_terms = tokenize(user_message);
    let frag_terms = tokenize(&fragment.content);
    let overlap = jaccard_similarity(&msg_terms, &frag_terms);
    score += overlap * 0.4;

    // 2. 时间衰减（越近的片段越相关）
    let age_hours = hours_since(fragment.created_at);
    let recency = 1.0 / (1.0 + age_hours as f64 / 24.0); // 半衰期 24 小时
    score += recency * 0.2;

    // 3. 访问频率（被多次引用的片段更相关）
    let freq_boost = (fragment.source.access_count() as f64).min(5.0) / 5.0;
    score += freq_boost * 0.1;

    // 4. 类型加权
    let type_boost = match fragment.kind:
        FragmentKind::FileContent { .. } => 0.3,  // 文件内容通常高相关
        FragmentKind::RepoMap => 0.2,
        FragmentKind::UserMemory(_) => 0.25,
        FragmentKind::LearnedPattern { .. } => 0.2,
        FragmentKind::ToolCallResult => 0.15,
        _ => 0.1,
    ;
    score += type_boost;

    // 5. 固定片段直接满分
    if fragment.pinned {
        return 1.0;
    }

    score.min(1.0)
}
```

### 6.4 压缩策略

按 [07](07-mechanisms-to-adopt.md) B1 的四层压缩流水线：

```rust
/// 尝试压缩一个片段
fn try_compress(fragment: &ContextFragment) -> Option<ContextFragment> {
    match &fragment.kind:
        // 工具调用结果：保留首尾 + 错误信息
        FragmentKind::ToolCallResult => {
            let compressed = truncate_tool_result(&fragment.content, MAX_TOOL_RESULT_LINES);
            Some(fragment.with_content(compressed))
        }

        // 文件内容：保留头尾 + 行号骨架
        FragmentKind::FileContent { .. } => {
            let compressed = skeleton_file(&fragment.content, MAX_FILE_LINES);
            Some(fragment.with_content(compressed))
        }

        // 对话历史：用摘要替代
        FragmentKind::ConversationHistory => {
            // 这里需要异步调用 LLM 生成摘要
            // 初版用简单截断，后续接入 LLM 摘要
            let compressed = truncate_messages(&fragment.content, MAX_HISTORY_TOKENS);
            Some(fragment.with_content(compressed))
        }

        // Repo Map：减少符号细节，只保留文件名 + 顶级符号
        FragmentKind::RepoMap => {
            let compressed = compact_repo_map(&fragment.content);
            Some(fragment.with_content(compressed))
        }

        // 记忆：用 abstract_text 替代完整内容
        FragmentKind::UserMemory(_) => {
            if let Some(abstract_text) = &fragment.source.abstract_text() {
                Some(fragment.with_content(abstract_text.clone()))
            } else {
                None  // 无法压缩
            }
        }

        // System / Runtime 层不压缩
        _ => None,
    }
}
```

---

## 7. Crate 结构

```
crates/context-compiler/
├── Cargo.toml
├── src/
│   ├── lib.rs              # 公开 API
│   ├── types.rs            # 数据模型（§3, §5 的类型定义）
│   ├── pipeline.rs         # CompilationPipeline 主流程（§6）
│   ├── layers/
│   │   ├── mod.rs
│   │   ├── system.rs       # System 层收集
│   │   ├── runtime.rs      # Runtime 层收集
│   │   ├── session.rs      # Session 层收集
│   │   ├── project.rs      # Project 层收集（含 Repo Map）
│   │   ├── user.rs         # User 层收集（含记忆检索）
│   │   └── experience.rs   # Agent Experience 层收集
│   ├── repo_map/
│   │   ├── mod.rs
│   │   ├── extractor.rs    # 符号提取（tree-sitter / regex 降级）
│   │   ├── scorer.rs       # 重要性评分
│   │   ├── renderer.rs     # 紧凑 Markdown 表示
│   │   └── cache.rs        # 文件级缓存
│   ├── memory/
│   │   ├── mod.rs
│   │   ├── store.rs        # 记忆 CRUD
│   │   ├── search.rs       # 检索（FTS5 + 评分）
│   │   ├── extract.rs      # 会话总结 → 记忆提取
│   │   └── decay.rs        # 衰减与清理
│   ├── scoring.rs          # 相关性评分
│   ├── compression.rs      # 压缩策略
│   ├── storage.rs          # SQLite 持久化
│   └── error.rs
└── tests/
    ├── pipeline_tests.rs
    ├── repo_map_tests.rs
    ├── memory_tests.rs
    └── fixtures/
```

### 7.1 依赖

```toml
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.31", features = ["bundled", "fts5"] }
uuid = { version = "1", features = ["v4"] }
chrono = { version = "0.4", features = ["serde"] }
tree-sitter = "0.24"
tree-sitter-rust = "0.23"
tree-sitter-typescript = "0.23"
tree-sitter-python = "0.23"
# 更多语言 grammar 按需添加
sha2 = "0.10"
regex = "1"
tracing = "0.1"
thiserror = "1"
```

不依赖 `tauri`，不依赖 `runtime`。

---

## 8. UI 设计

### 8.1 上下文面板

位于对话视图侧栏或可展开面板：

| 区域       | 内容                                                          |
| ---------- | ------------------------------------------------------------- |
| 层概览     | 六层饼图或堆叠条，显示每层占用的 token 比例                   |
| 片段列表   | 按层分组，每个片段显示：类型图标 + 标题 + token 数 + 相关度条 |
| 固定/取消  | 每个片段旁有图钉按钮，点击固定/取消固定                       |
| 裁剪详情   | "已省略" 折叠区，展开显示被裁剪的片段及原因                   |
| 搜索       | 在当前上下文中搜索关键词                                      |
| Token 计数 | 底部显示：已用 / 模型窗口，百分比                             |

### 8.2 Repo Map 视图

| 区域     | 内容                                           |
| -------- | ---------------------------------------------- |
| 文件树   | 可折叠的目录树，每个文件显示符号数与重要性色条 |
| 符号列表 | 点击文件展开符号，显示签名与引用关系           |
| 搜索     | 按符号名搜索                                   |
| 刷新     | 手动触发增量更新                               |
| 状态     | 索引状态：文件数、符号数、上次更新时间         |

### 8.3 记忆管理页

位于设置 → 记忆：

| 区域      | 内容                                                             |
| --------- | ---------------------------------------------------------------- |
| 记忆列表  | 按层分组（中期 / 长期），每条显示标题 + 标签 + 置信度 + 最后访问 |
| 编辑      | 点击编辑记忆内容（Markdown 编辑器）                              |
| 删除/归档 | 低置信度记忆标灰，可批量归档                                     |
| 导入/导出 | 导出为 Markdown 文件；从文件导入                                 |
| 搜索      | 全文搜索记忆内容                                                 |
| 统计      | 记忆总数、各层分布、平均置信度                                   |

---

## 9. 分阶段实施

| 阶段         | 内容                                                     | 里程碑                                   |
| ------------ | -------------------------------------------------------- | ---------------------------------------- |
| **Phase 2a** | `CompilationPipeline` 骨架 + System/Runtime/Session 三层 | 上下文按层组装可用；上下文面板显示层分布 |
| **Phase 2b** | SQLite 记忆存储 + FTS5 检索                              | 中期/长期记忆 CRUD 可用；记忆管理页      |
| **Phase 2c** | Repo Map L3（正则提取） + 紧凑表示                       | 基本仓库感知可用；Project 层注入         |
| **Phase 3a** | Repo Map L1（tree-sitter） + 重要性评分                  | 精确符号索引；评分驱动的 Repo Map        |
| **Phase 3b** | 记忆提取（会话总结 → 记忆候选）                          | 自动从会话中学习；记忆衰减与清理         |
| **Phase 3c** | Agent Experience 层 + 压缩策略                           | 完整六层上下文；工具结果/文件内容压缩    |
| **Phase 4**  | 语义检索（embedding 增强）                               | 混合检索（FTS + 向量 + RRF 融合）        |

---

## 10. 待决问题

| 问题                      | 选项                                   | 倾向                                               |
| ------------------------- | -------------------------------------- | -------------------------------------------------- |
| 符号提取的初始方案        | tree-sitter 一步到位 / 正则先跑起来    | 正则先跑（Phase 2c），tree-sitter 跟进（Phase 3a） |
| 记忆注入是否需要 LLM 重排 | FTS 排序够用 / 需要 cross-encoder 重排 | 先 FTS，效果不够再加重排                           |
| 压缩是否用 LLM            | 规则截断 / LLM 摘要                    | 初版规则截断；Phase 3c 接入 LLM 摘要（后台异步）   |
| 记忆的作用域隔离          | 按项目路径 / 按 workspace ID           | 按项目路径（与文件系统一致，用户直觉匹配）         |
| 上下文面板的更新频率      | 每次消息后 / 定时 / 手动               | 每次消息发送前自动编译；面板实时显示               |
| Repo Map 的增量更新触发   | 文件保存时 / 定时轮询 / git hook       | 文件保存时（通过 workspace crate 的文件监听）      |
| embedding 模型选择        | 本地小模型 / API 调用 / 暂不做         | Phase 4 评估；初版用 FTS5 足够                     |

---

## 11. 与现有研究的对应

| 本研究             | 对应来源                                                                  |
| ------------------ | ------------------------------------------------------------------------- |
| 六层上下文         | [07](07-mechanisms-to-adopt.md) A2（提示词分区）+ A5（动态状态不进前缀）  |
| Repo Map           | [07](07-mechanisms-to-adopt.md) A8（Aider 个性化 PageRank）               |
| 四层压缩           | [07](07-mechanisms-to-adopt.md) B1（Claude / OpenHands / Letta 四层压缩） |
| 双阈值触发         | [07](07-mechanisms-to-adopt.md) B2（Crush 常数）                          |
| FTS5 + trigram     | [07](07-mechanisms-to-adopt.md) B5（Hermes state.db）                     |
| 记忆分层           | [07](07-mechanisms-to-adopt.md) B8/B11（Hermes / OpenViking / TencentDB） |
| 记忆 Markdown 为主 | [07](07-mechanisms-to-adopt.md) B12（用户可检查可编辑）                   |
| 压缩可逆           | [07](07-mechanisms-to-adopt.md) B13（TencentDB node_id 回溯）             |
| 混合检索           | [07](07-mechanisms-to-adopt.md) B14（FTS + 向量 + RRF）                   |
| 记忆注入预算       | [07](07-mechanisms-to-adopt.md) B15（条数/字符/超时三重限制）             |
| 稳定前缀 + cache   | [09](09-system-prompt-optimization.md) 原则 8（稳定前缀 → cache hit）     |
