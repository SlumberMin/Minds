# Model Router 设计

> 状态：设计草案，Phase 3–4 落地时修订。代码片段为示意，不是最终签名。
> 前置阅读：[架构总览](../architecture/README.md) · [Runtime Adapter](../architecture/runtime-adapter.md) · [可吸收机制](07-mechanisms-to-adopt.md)

---

## 1. 现状与动机

### 1.1 现状

| 能力            | 状态                                            |
| --------------- | ----------------------------------------------- |
| 手动切换模型    | ✅ `HostCommand::SwitchModel` → OMP `set_model` |
| 自定义 Provider | ✅ 合并式写入 `models.yml`                      |
| 模型列表        | ✅ `list_models` 命令                           |
| 路由策略        | ❌ 无                                           |
| 自动回退        | ❌ 无                                           |
| 预算控制        | ❌ 无                                           |
| 能力匹配        | ❌ 无                                           |
| 成本可观测      | ❌ 无                                           |

### 1.2 动机

参考 LiteLLM 的设计，成熟的多模型管理需要：多 Provider 统一接口、别名、回退、重试、速率限制、路由、成本控制、负载均衡。Minds 作为桌面应用不需要服务端负载均衡，但前六项是刚需。

### 1.3 设计原则

1. **Router 做决策，Runtime 做通信。** Router 输出"用哪个模型"的决定；实际的 API 调用仍由 OMP 直接发往 Provider，不在中间加代理层。
2. **本地配置优先。** 路由规则、预算、成本数据全部存在本地 SQLite，不依赖云端路由服务。
3. **渐进增强。** 手动模式（当前行为）永远可用；路由是可选叠加，不改变已有工作流。
4. **成本数据允许缺失。** 没有定价的模型照常参与路由，只是成本策略不可用。

---

## 2. 架构位置

```
渲染层（设置页 / 上下文面板）
    │  模型配置 · 路由规则 · 预算设置
    ▼
┌─────────────────────────────────────────────────────┐
│  crates/model-router                                  │
│                                                       │
│  ┌──────────┐  ┌──────────┐  ┌───────────────────┐  │
│  │ ModelRegistry │ RoutingEngine │ BudgetTracker │  │
│  └──────────┘  └──────────┘  └───────────────────┘  │
│         ▲              │               │              │
│         │              ▼               │              │
│  ┌──────────┐  ┌──────────────────┐   │              │
│  │ SQLite   │  │ RoutingDecision  │   │              │
│  │ 持久化   │  │ (内存)           │◄──┘              │
│  └──────────┘  └──────────────────┘                  │
└─────────────────────────────────────────────────────┘
         │                        ▲
         │ model_registry 查询     │ resolve() 返回决策
         │                        │
┌────────▼────────────────────────┴──────────────────┐
│  crates/runtime / crates/runtime-omp                 │
│  HostCommand::SwitchModel ← RoutingDecision          │
│  → OMP set_model → Provider API                      │
└──────────────────────────────────────────────────────┘
```

Router 位于 `crates/model-router`，是一个纯 Rust crate，不依赖 `tauri`。它：

- 从 SQLite 加载模型配置与路由规则；
- 在内存中执行路由决策；
- 输出 `RoutingDecision` 供 `crates/runtime` 在发送消息前调用 `SwitchModel`。

---

## 3. 数据模型

### 3.1 Rust 类型定义

```rust
// ──────────────────────────────────────────────
// 模型配置
// ──────────────────────────────────────────────

/// 模型能力标记（位域，可组合）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelCapabilities: u32 {
    const TEXT          = 0b0000_0001;
    const VISION        = 0b0000_0010;
    const TOOL_CALLING  = 0b0000_0100;
    const LONG_CONTEXT  = 0b0000_1000; // >= 100k tokens
    const CODE_SPECIAL  = 0b0001_0000; // 代码特化模型
    const REASONING     = 0b0010_0000; // 深度推理（thinking）
    const MULTILINGUAL  = 0b0100_0000;
    const STREAMING     = 0b1000_0000;
}

/// 单个模型的完整配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub id: ModelId,                  // 内部唯一标识（UUID）
    pub provider_id: String,          // Provider 标识（"anthropic", "openai" ...）
    pub model_id: String,             // Provider 侧的模型 ID（"claude-sonnet-4-20250514"）
    pub alias: Option<String>,        // 用户自定义别名（"主力", "快速"）
    pub display_name: String,         // 显示名称

    // 能力与限制
    pub capabilities: ModelCapabilities,
    pub context_window: Option<u32>,  // token 数，None 表示未知
    pub max_output_tokens: Option<u32>,

    // 成本（USD / 1k token）；None 表示未知
    pub cost_per_1k_input: Option<f64>,
    pub cost_per_1k_output: Option<f64>,
    // 缓存价格（如有）
    pub cost_per_1k_cache_write: Option<f64>,
    pub cost_per_1k_cache_read: Option<f64>,

    // 元数据
    pub is_available: bool,           // 当前是否可用（API key 已配置、未下线）
    pub tags: Vec<String>,            // 用户自定义标签
    pub notes: Option<String>,        // 用户备注
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ──────────────────────────────────────────────
// 路由规则
// ──────────────────────────────────────────────

/// 路由策略类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RoutingStrategy {
    /// 手动选择（默认）—— 用户显式指定，Router 不干预
    Manual,
    /// 按任务类型路由
    TaskBased { rules: Vec<TaskRoutingRule> },
    /// 按能力需求路由
    CapabilityBased { rules: Vec<CapabilityRoutingRule> },
    /// 按预算约束路由
    CostBased { rules: Vec<CostRoutingRule> },
    /// 组合策略：按优先级依次匹配
    Composite { rules: Vec<WeightedRule> },
}

/// 任务类型 → 模型偏好
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRoutingRule {
    pub task_type: TaskType,
    pub preferred_model_ids: Vec<ModelId>,   // 按优先级排序
    pub fallback_model_ids: Vec<ModelId>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskType {
    Coding,        // 代码编写、重构
    Analysis,      // 代码分析、审查
    Writing,       // 文档、文案
    Conversation,  // 日常对话
    Research,      // 调研、总结
    Translation,   // 翻译
    Custom(String), // 用户自定义类型
}

/// 能力需求 → 模型偏好
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityRoutingRule {
    pub required_capabilities: ModelCapabilities,  // 必须满足的能力
    pub preferred_model_ids: Vec<ModelId>,          // 满足能力时的偏好
    pub fallback_model_ids: Vec<ModelId>,           // 无完全匹配时的降级
}

/// 预算约束 → 模型偏好
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostRoutingRule {
    pub max_cost_per_1k_input: f64,
    pub max_cost_per_1k_output: f64,
    pub preferred_model_ids: Vec<ModelId>,
}

/// 组合策略中的加权规则
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeightedRule {
    pub condition: RoutingCondition,
    pub model_ids: Vec<ModelId>,
    pub weight: f64,          // 0.0–1.0，用于多条件同时满足时的加权选择
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RoutingCondition {
    TaskIs(TaskType),
    RequiresCapability(ModelCapabilities),
    BudgetUnder(f64),           // 剩余预算低于此值时触发
    ContextExceeds(u32),        // 上下文超过此 token 数时触发
    Always,                     // 无条件匹配
}

// ──────────────────────────────────────────────
// 路由决策
// ──────────────────────────────────────────────

/// 路由引擎的输出
#[derive(Debug, Clone)]
pub struct RoutingDecision {
    pub selected: ModelConfig,
    pub reason: RoutingReason,
    pub fallback_history: Vec<FallbackAttempt>,
    pub estimated_cost: Option<CostEstimate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RoutingReason {
    ManualSelection,
    TaskMatch { task_type: TaskType, rule_index: usize },
    CapabilityMatch { required: ModelCapabilities },
    CostOptimal { estimated_savings: f64 },
    Fallback { original_model: ModelId, error: String },
    Default,                      // 无规则命中，使用全局默认
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FallbackAttempt {
    pub model_id: ModelId,
    pub error: String,
    pub attempted_at: DateTime<Utc>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostEstimate {
    pub input_cost: f64,
    pub output_cost: f64,
    pub total_cost: f64,
    pub based_on_tokens: Option<(u32, u32)>, // (input, output) 估算
}

// ──────────────────────────────────────────────
// 预算控制
// ──────────────────────────────────────────────

/// 预算作用域
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetScope {
    Session,    // 单个会话
    Task,       // 单个任务（子 Agent 等）
    Daily,      // 每日全局
    Monthly,    // 每月全局
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetConfig {
    pub scope: BudgetScope,
    pub max_cost_usd: f64,           // 硬上限
    pub warn_at_percent: f64,        // 0.0–1.0，到达此比例时警告
    pub max_tokens_per_session: Option<u64>, // token 硬上限（可选）
    pub hard_stop: bool,             // true = 超限后拒绝发送；false = 仅警告
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetUsage {
    pub scope: BudgetScope,
    pub scope_id: String,            // session_id / task_id / "daily:2026-12-15"
    pub spent_usd: f64,
    pub tokens_used: u64,
    pub started_at: DateTime<Utc>,
    pub last_updated: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub enum BudgetVerdict {
    Allowed { remaining_usd: f64 },
    Warning { remaining_usd: f64, percent_used: f64 },
    Exceeded { spent_usd: f64, limit_usd: f64 },
}
```

### 3.2 SQLite Schema

```sql
-- 模型配置表
CREATE TABLE model_configs (
    id              TEXT PRIMARY KEY,           -- UUID
    provider_id     TEXT NOT NULL,
    model_id        TEXT NOT NULL,              -- Provider 侧 ID
    alias           TEXT,
    display_name    TEXT NOT NULL,

    -- 能力（位域存为整数）
    capabilities    INTEGER NOT NULL DEFAULT 1, -- ModelCapabilities bits
    context_window  INTEGER,
    max_output_tokens INTEGER,

    -- 成本
    cost_per_1k_input   REAL,
    cost_per_1k_output  REAL,
    cost_per_1k_cache_write REAL,
    cost_per_1k_cache_read  REAL,

    -- 元数据
    is_available    INTEGER NOT NULL DEFAULT 1, -- boolean
    tags            TEXT NOT NULL DEFAULT '[]', -- JSON array
    notes           TEXT,
    created_at      TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at      TEXT NOT NULL DEFAULT (datetime('now')),

    UNIQUE(provider_id, model_id)
);

CREATE INDEX idx_model_configs_provider ON model_configs(provider_id);
CREATE INDEX idx_model_configs_alias ON model_configs(alias) WHERE alias IS NOT NULL;

-- 路由规则表（一个策略包含多条规则，按 priority 排序）
CREATE TABLE routing_rules (
    id              TEXT PRIMARY KEY,           -- UUID
    strategy_id     TEXT NOT NULL,              -- 所属策略组
    priority        INTEGER NOT NULL DEFAULT 0, -- 匹配优先级（升序）
    rule_type       TEXT NOT NULL,              -- "task" | "capability" | "cost" | "weighted"
    condition_json  TEXT NOT NULL,              -- 条件序列化为 JSON
    preferred_models_json TEXT NOT NULL,        -- ["model_id_1", "model_id_2"]
    fallback_models_json  TEXT NOT NULL DEFAULT '[]',
    is_active       INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_routing_rules_strategy ON routing_rules(strategy_id);

-- 路由策略表（顶层配置）
CREATE TABLE routing_strategies (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    strategy_type   TEXT NOT NULL,              -- "manual" | "task_based" | "capability_based" | "cost_based" | "composite"
    is_active       INTEGER NOT NULL DEFAULT 1, -- 同一时间只有一个 active
    config_json     TEXT,                       -- 策略级配置
    created_at      TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at      TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 激活策略唯一约束（应用层保证，此处辅助查询）
CREATE UNIQUE INDEX idx_routing_strategies_active
    ON routing_strategies(is_active) WHERE is_active = 1;

-- 预算配置表
CREATE TABLE budget_configs (
    id              TEXT PRIMARY KEY,
    scope           TEXT NOT NULL,              -- "session" | "task" | "daily" | "monthly"
    scope_id        TEXT NOT NULL DEFAULT '',   -- 具体 session_id 等
    max_cost_usd    REAL NOT NULL,
    warn_at_percent REAL NOT NULL DEFAULT 0.8,
    max_tokens      INTEGER,
    hard_stop       INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at      TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 预算使用记录表
CREATE TABLE budget_usage (
    id              TEXT PRIMARY KEY,
    scope           TEXT NOT NULL,
    scope_id        TEXT NOT NULL,
    spent_usd       REAL NOT NULL DEFAULT 0.0,
    tokens_used     INTEGER NOT NULL DEFAULT 0,
    started_at      TEXT NOT NULL DEFAULT (datetime('now')),
    last_updated    TEXT NOT NULL DEFAULT (datetime('now')),

    UNIQUE(scope, scope_id)
);

-- 模型使用日志（用于成本统计与路由效果评估）
CREATE TABLE model_usage_log (
    id              TEXT PRIMARY KEY,
    session_id      TEXT NOT NULL,
    model_id        TEXT NOT NULL,              -- FK → model_configs.id
    provider_id     TEXT NOT NULL,
    task_type       TEXT,                       -- 本次使用的任务类型标注
    input_tokens    INTEGER NOT NULL DEFAULT 0,
    output_tokens   INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
    cost_usd        REAL,
    routing_reason  TEXT,                       -- 路由原因（JSON）
    was_fallback    INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_model_usage_log_session ON model_usage_log(session_id);
CREATE INDEX idx_model_usage_log_date ON model_usage_log(created_at);
CREATE INDEX idx_model_usage_log_model ON model_usage_log(model_id);
```

---

## 4. 路由算法

### 4.1 核心流程

```
fn resolve(request: RoutingRequest) -> RoutingDecision:
    输入: RoutingRequest {
        session_id: String,
        task_type: Option<TaskType>,
        required_capabilities: ModelCapabilities,
        estimated_input_tokens: u32,
        user_override: Option<ModelId>,   // 用户手动指定
    }

    // 1. 用户手动覆盖优先
    if let Some(override_id) = request.user_override:
        return RoutingDecision {
            selected: registry.get(override_id),
            reason: ManualSelection,
            fallback_history: [],
            estimated_cost: estimate_cost(override_id, request),
        }

    // 2. 预算检查（在路由之前，避免选了也用不了）
    let verdict = budget_tracker.check(request.session_id)
    match verdict:
        Exceeded { .. } if budget_config.hard_stop:
            return Err(BudgetExceeded)
        Warning { .. }:
            emit_warning(verdict)  // 非阻塞，通知 UI
        _ => ()

    // 3. 加载当前激活策略
    let strategy = db.load_active_strategy()

    // 4. 按策略类型执行路由
    let candidates = match strategy:
        Manual:
            // 手动模式：返回全局默认模型
            registry.get_default()

        TaskBased:
            // 按任务类型匹配
            let task = request.task_type.unwrap_or(Conversation)
            let rule = strategy.rules.iter()
                .find(|r| r.task_type == task)
                .or_else(|| strategy.rules.iter().find(|r| r.task_type == Conversation))
            rule.preferred_model_ids

        CapabilityBased:
            // 按能力需求过滤
            let capable = registry.all().filter(|m|
                m.capabilities.contains(request.required_capabilities)
            )
            // 在满足能力的模型中，按成本排序取最优
            capable.sort_by_cost()

        CostBased:
            // 在预算范围内选最优
            let budget = budget_tracker.remaining(request.session_id)
            registry.all().filter(|m|
                m.cost_per_1k_input.unwrap_or(0) <= budget.max_per_1k_input
            ).sort_by_cost()

        Composite:
            // 多条件加权评分
            let mut scores: HashMap<ModelId, f64> = HashMap::new()
            for rule in strategy.rules:
                if rule.condition.matches(request):
                    for (i, model_id) in rule.model_ids.iter().enumerate():
                        let rank_score = 1.0 / (1.0 + i as f64)  // 排名衰减
                        *scores.entry(model_id).or_insert(0.0) += rule.weight * rank_score
            scores.into_iter()
                .sorted_by(|_, a, _, b| b.cmp(a))
                .map(|(id, _)| id)
                .collect()

    // 5. 从候选列表中选第一个可用的
    let selected = candidates.iter()
        .find(|id| registry.get(id).is_available)

    // 6. 如果无可用候选，降级到全局默认
    let selected = selected.unwrap_or_else(|| registry.get_default())

    // 7. 返回决策
    RoutingDecision {
        selected: registry.get(selected),
        reason: compute_reason(strategy, request),
        fallback_history: [],
        estimated_cost: estimate_cost(selected, request),
    }
```

### 4.2 回退算法

```
fn resolve_with_fallback(request: RoutingRequest) -> RoutingDecision:
    let mut decision = resolve(request)
    let mut attempts: Vec<FallbackAttempt> = vec![]

    loop:
        match runtime.try_switch_and_send(decision.selected, request):
            Ok(response):
                // 记录使用量
                budget_tracker.record(response.usage)
                model_usage_log.insert(response.usage)
                decision.fallback_history = attempts
                return decision

            Err(ModelError::RateLimited | ModelError::ServerError | ModelError::Timeout):
                // 可回退的错误
                attempts.push(FallbackAttempt {
                    model_id: decision.selected.id,
                    error: err.to_string(),
                    attempted_at: Utc::now(),
                    duration_ms: elapsed,
                })

                // 从当前策略的 fallback 列表取下一个
                let next = strategy.next_fallback(decision.selected.id)
                if let Some(next_model) = next:
                    decision.selected = registry.get(next_model)
                    decision.reason = Fallback { ... }
                    continue
                else:
                    // 无更多 fallback，尝试全局默认（如果还没试过）
                    if decision.selected.id != registry.default_id():
                        decision.selected = registry.get_default()
                        continue
                    else:
                        return Err(NoAvailableModel)

            Err(ModelError::AuthError | ModelError::ModelNotFound):
                // 不可回退的错误（配置问题，重试无意义）
                return Err(err)
```

### 4.3 成本估算

```
fn estimate_cost(model: &ModelConfig, request: &RoutingRequest) -> Option<CostEstimate>:
    let input_cost = model.cost_per_1k_input?;
    let output_cost = model.cost_per_1k_output?;

    // 如果有缓存价格，考虑缓存命中率（默认假设 80% 命中）
    let cache_read_cost = model.cost_per_1k_cache_read.unwrap_or(input_cost);
    let cache_write_cost = model.cost_per_1k_cache_write.unwrap_or(input_cost * 1.25);

    let estimated_input = request.estimated_input_tokens as f64;
    let cache_hit_ratio = 0.8;  // 可配置

    let effective_input_cost =
        estimated_input * cache_hit_ratio * cache_read_cost / 1000.0
        + estimated_input * (1.0 - cache_hit_ratio) * cache_write_cost / 1000.0;

    // 输出 token 估算：通常为输入的 30%（粗糙但够用）
    let estimated_output = estimated_input * 0.3;
    let effective_output_cost = estimated_output * output_cost / 1000.0;

    Some(CostEstimate {
        input_cost: effective_input_cost,
        output_cost: effective_output_cost,
        total_cost: effective_input_cost + effective_output_cost,
        based_on_tokens: Some((estimated_input as u32, estimated_output as u32)),
    })
```

---

## 5. 回退链配置

回退链是路由的核心安全网。配置方式：

```yaml
# 示例：路由策略配置文件（用户编辑，导入到 SQLite）
strategy:
  type: composite
  rules:
    - condition: { type: TaskIs, task_type: Coding }
      models: ["claude-sonnet-4-20250514", "gpt-4.1", "gemini-2.5-pro"]
      weight: 1.0

    - condition: { type: RequiresCapability, capabilities: ["vision"] }
      models: ["claude-sonnet-4-20250514", "gpt-4.1", "gemini-2.5-pro"]
      weight: 0.8

    - condition: { type: ContextExceeds, tokens: 100000 }
      models: ["claude-sonnet-4-20250514", "gemini-2.5-pro"]
      weight: 0.9

    - condition: { type: Always }
      models: ["claude-sonnet-4-20250514"]
      weight: 0.5

fallback_chain:
  - "claude-sonnet-4-20250514"
  - "gpt-4.1"
  - "gemini-2.5-pro"
  - "claude-3-5-sonnet" # 上一代兜底
```

---

## 6. 预算控制

### 6.1 预算生命周期

```
创建预算配置 → 会话/任务开始时初始化 BudgetUsage → 每次 API 响应后更新用量
                                                    ↓
                                          检查是否触发 warn / exceed
                                                    ↓
                                    Warning → UI 通知（非阻塞）
                                    Exceeded + hard_stop → 拒绝发送
                                    Exceeded + !hard_stop → UI 警告但允许继续
```

### 6.2 预算检查时机

| 时机       | 动作                                      |
| ---------- | ----------------------------------------- |
| 发送消息前 | 检查预算 → 超硬限则拒绝，接近警告线则通知 |
| API 响应后 | 记录实际用量（token 数 + 成本）           |
| 路由决策时 | 如果剩余预算低于阈值，切换到更便宜的模型  |
| 会话结束   | 汇总本次会话成本                          |

### 6.3 成本记录

每次 API 响应后，从 usage 数据计算成本并写入 `model_usage_log`：

```rust
fn record_usage(response: &ModelResponse, model: &ModelConfig) -> f64 {
    let input_cost = compute_cost(
        response.usage.input_tokens,
        response.usage.cache_write_tokens,
        response.usage.cache_read_tokens,
        model.cost_per_1k_input,
        model.cost_per_1k_cache_write,
        model.cost_per_1k_cache_read,
    );
    let output_cost = response.usage.output_tokens as f64
        * model.cost_per_1k_output.unwrap_or(0.0) / 1000.0;

    let total = input_cost + output_cost;

    // 写入日志
    db.insert_usage_log(ModelUsageLog {
        session_id: response.session_id.clone(),
        model_id: model.id.clone(),
        provider_id: model.provider_id.clone(),
        input_tokens: response.usage.input_tokens,
        output_tokens: response.usage.output_tokens,
        cache_write_tokens: response.usage.cache_write_tokens,
        cache_read_tokens: response.usage.cache_read_tokens,
        cost_usd: Some(total),
        routing_reason: Some(serde_json::to_string(&response.routing_reason).unwrap()),
        was_fallback: !response.fallback_history.is_empty(),
        ..Default::default()
    });

    // 更新预算
    budget_tracker.add_spending(response.session_id, total,
        response.usage.total_tokens());

    total
}
```

---

## 7. 与 Runtime Adapter 的集成

### 7.1 调用时序

```
用户发送消息
    │
    ▼
ConversationStore.submit(text)
    │
    ├── Router.resolve(RoutingRequest {
    │       session_id,
    │       task_type: detect_task_type(text),
    │       required_capabilities: detect_capabilities(text),
    │       estimated_input_tokens: count_tokens(context),
    │       user_override: None,
    │   })
    │   → RoutingDecision { selected: ModelConfig, reason, ... }
    │
    ├── RuntimeAdapter.submit(HostCommand::SwitchModel {
    │       provider: decision.selected.provider_id,
    │       model_id: decision.selected.model_id,
    │   })
    │   → OMP set_model
    │
    ├── RuntimeAdapter.submit(HostCommand::Prompt { text, images })
    │   → OMP prompt
    │
    └── 收到 TurnYielded 事件
        → Router.record_usage(response)
        → BudgetTracker.update()
```

### 7.2 任务类型自动检测

初版用关键词启发式，后续可改为小模型分类：

```rust
fn detect_task_type(text: &str) -> TaskType {
    let lower = text.to_lowercase();

    // 代码相关关键词
    let code_signals = ["fix", "bug", "implement", "refactor", "function",
        "class", "error", "compile", "test", "代码", "函数", "重构", "修复"];
    let writing_signals = ["write", "draft", "article", "email", "文档", "文案",
        "邮件", "撰写"];
    let analysis_signals = ["analyze", "review", "explain", "why", "分析",
        "审查", "解释", "原因"];
    let translation_signals = ["translate", "翻译", "译成"];

    // 简单计数，取最高
    let scores = [
        (TaskType::Coding, count_signals(&lower, &code_signals)),
        (TaskType::Writing, count_signals(&lower, &writing_signals)),
        (TaskType::Analysis, count_signals(&lower, &analysis_signals)),
        (TaskType::Translation, count_signals(&lower, &translation_signals)),
    ];

    scores.into_iter()
        .max_by_key(|(_, score)| *score)
        .filter(|(_, score)| *score > 0)
        .map(|(task, _)| task)
        .unwrap_or(TaskType::Conversation)
}
```

### 7.3 能力需求检测

```rust
fn detect_capabilities(text: &str, images: &[ImageRef]) -> ModelCapabilities {
    let mut caps = ModelCapabilities::TEXT;

    // 有图片附件 → 需要视觉能力
    if !images.is_empty() {
        caps |= ModelCapabilities::VISION;
    }

    // 文本中提及工具调用意图（如 "use the terminal", "run this"）
    // 或当前会话已启用工具 → 需要 tool_calling
    if has_tool_intent(text) || session_has_active_tools() {
        caps |= ModelCapabilities::TOOL_CALLING;
    }

    // 上下文超过 80k → 标记需要长上下文
    if estimate_context_tokens() > 80_000 {
        caps |= ModelCapabilities::LONG_CONTEXT;
    }

    caps
}
```

---

## 8. UI 设计

### 8.1 模型管理页

位于设置 → 模型：

| 区域     | 内容                                                         |
| -------- | ------------------------------------------------------------ |
| 模型列表 | 表格形式：名称、Provider、能力标签、成本、可用性状态         |
| 能力标签 | 彩色标签：`vision` `tools` `long-context` `code` `reasoning` |
| 成本显示 | 输入/输出价格，未知显示 "—"；月估算（基于近期用量）          |
| 添加模型 | 从已知 Provider 发现，或手动填写                             |
| 别名管理 | 给常用模型设置短名称                                         |
| 默认模型 | 设置全局默认和每个任务类型的默认                             |

### 8.2 路由规则编辑器

| 区域     | 内容                                                                                 |
| -------- | ------------------------------------------------------------------------------------ |
| 策略选择 | 下拉选择当前激活策略（Manual / TaskBased / CapabilityBased / CostBased / Composite） |
| 规则列表 | 可排序的规则卡片，每条显示条件摘要 + 目标模型                                        |
| 规则编辑 | 条件类型选择器 + 模型多选（带拖拽排序）                                              |
| 回退链   | 可视化回退顺序，拖拽调整                                                             |
| 测试面板 | 输入模拟请求，预览路由结果（不实际发送）                                             |

### 8.3 预算面板

| 区域         | 内容                                          |
| ------------ | --------------------------------------------- |
| 当前用量     | 进度条：已用 / 预算，颜色渐变（绿 → 黄 → 红） |
| 预算配置     | 按 scope 设置上限和警告阈值                   |
| 历史趋势     | 日/周/月成本折线图                            |
| 模型用量分布 | 各模型使用占比（饼图或堆叠柱状图）            |

### 8.4 会话内指示器

在对话输入框旁显示：

- 当前选中模型名称（可点击切换）
- 路由原因图标（如任务匹配 → 小标签 "Coding"）
- 预算警告（接近上限时显示黄色/红色指示）

---

## 9. Crate 结构

```
crates/model-router/
├── Cargo.toml
├── src/
│   ├── lib.rs              # 公开 API
│   ├── types.rs            # 数据模型（§3.1 的类型定义）
│   ├── registry.rs         # ModelRegistry：模型配置的 CRUD + 缓存
│   ├── engine.rs           # RoutingEngine：路由决策核心（§4）
│   ├── budget.rs           # BudgetTracker：预算跟踪与检查
│   ├── cost.rs             # 成本计算
│   ├── storage.rs          # SQLite 持久化（§3.2 schema 的 rusqlite 绑定）
│   ├── detect.rs           # 任务类型与能力需求检测（§7.2, §7.3）
│   └── error.rs            # 错误类型
└── tests/
    ├── routing_tests.rs    # 路由决策测试
    ├── budget_tests.rs     # 预算控制测试
    └── fixtures/           # 测试用模型配置与规则
```

### 9.1 依赖

```toml
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.31", features = ["bundled"] }
uuid = { version = "1", features = ["v4"] }
chrono = { version = "0.4", features = ["serde"] }
bitflags = "2"
thiserror = "1"
tracing = "0.1"
```

不依赖 `tauri`，不依赖 `runtime`，不依赖 OMP 的任何类型。

---

## 10. 分阶段实施

| 阶段         | 内容                                         | 里程碑                                         |
| ------------ | -------------------------------------------- | ---------------------------------------------- |
| **Phase 3a** | `ModelRegistry` + SQLite 持久化 + 成本记录   | 模型配置 CRUD 可用；设置页显示模型列表与成本   |
| **Phase 3b** | `RoutingEngine` 基础版（Manual + TaskBased） | 任务类型路由可用；会话内显示当前模型与路由原因 |
| **Phase 3c** | `BudgetTracker` + 预算面板                   | 预算配置、警告、硬停止可用                     |
| **Phase 4a** | CapabilityBased + CostBased + Composite 策略 | 完整路由策略；规则编辑器 UI                    |
| **Phase 4b** | 回退链 + 自动重试                            | 模型失败自动切换；回退历史可查                 |
| **Phase 5**  | 成本统计面板 + 智能推荐                      | 用量趋势可视化；基于历史使用推荐模型           |

---

## 11. 待决问题

| 问题                             | 选项                                               | 倾向                                                           |
| -------------------------------- | -------------------------------------------------- | -------------------------------------------------------------- |
| 成本数据从哪来                   | 用户手动填 / 内置定价表 / 自动从 Provider API 拉取 | 内置定价表（定期更新）+ 用户可覆盖                             |
| 任务类型检测精度                 | 关键词启发式 / 小模型分类器 / 用户手动标注         | 先启发式，预留分类器接口                                       |
| 路由决策是否可被 UI 覆盖         | 总是可覆盖 / 仅手动模式可覆盖 / 可配置             | 总是可覆盖（用户永远有最终决定权）                             |
| 多 Provider 的 API key 管理      | Minds 自己管 / 全部委托 OMP                        | 委托 OMP（`omp config`），Minds 只读                           |
| 定价表更新机制                   | 内置 + 版本更新 / 运行时拉取                       | 内置 + 应用更新；不做运行时拉取                                |
| 是否支持模型热切换（不中断对话） | 支持 / 不支持                                      | 取决于 OMP 的 `set_model` 是否支持热切换；先按需要重新发送处理 |

---

## 12. 与现有研究的对应

| 本研究     | 对应 [07-mechanisms-to-adopt](07-mechanisms-to-adopt.md)                   |
| ---------- | -------------------------------------------------------------------------- |
| 成本可观测 | C3：成本追踪是生产 Agent 第一指标                                          |
| 路由策略   | LiteLLM 研究：多 Provider 路由、回退、负载均衡                             |
| 预算控制   | 自建（参考 Anthropic 的 usage tracking）                                   |
| 能力匹配   | [04](04-comparison-and-reuse.md) §3：OMP `get_available_models` 的能力字段 |
