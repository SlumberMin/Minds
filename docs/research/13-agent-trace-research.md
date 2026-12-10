# Agent Trace 与可观测性方案研究

> 2026-12-10 · 研究 OpenTelemetry GenAI、Langfuse、Arize Phoenix，为 Minds 设计 Agent Trace 系统。

---

## 1. OpenTelemetry GenAI 语义约定

**来源：** [open-telemetry/semantic-conventions-genai](https://github.com/open-telemetry/semantic-conventions-genai)
**状态：** Development（尚未稳定）

### Span 类型

| Span Kind    | `gen_ai.operation.name`     | 用途                     |
| ------------ | --------------------------- | ------------------------ |
| Inference    | `chat` / `generate_content` | LLM 补全调用             |
| Embeddings   | `embeddings`                | 向量嵌入生成             |
| Retrieval    | `retrieval`                 | RAG / 知识检索           |
| Execute Tool | `execute_tool`              | 工具执行                 |
| Invoke Agent | `invoke_agent`              | Agent 调用（内部或远程） |
| Plan         | `plan`                      | Agent 规划步骤           |
| Memory       | `memory`                    | 记忆操作                 |

### 关键属性

- `gen_ai.provider.name`（必填）— `openai`、`anthropic` 等
- `gen_ai.request.model` / `gen_ai.response.model`
- `gen_ai.usage.input_tokens` / `gen_ai.usage.output_tokens`
- `gen_ai.response.finish_reasons`
- `gen_ai.agent.name` / `gen_ai.agent.id`
- `gen_ai.tool.name` / `gen_ai.tool.type`

### Agent Span 层级

```
invoke_agent (root)
  ├── chat (LLM 推理)
  ├── execute_tool (工具执行)
  │   └── chat (处理工具结果)
  └── chat (最终响应)
```

### 评估

- 属性命名可作为互操作标准
- 仅采用约定，不引入 OTel SDK（桌面应用不需要 collector）

---

## 2. Langfuse

**来源：** [langfuse/langfuse](https://github.com/langfuse/langfuse)
**技术栈：** Next.js + ClickHouse + PostgreSQL

### 数据模型

```
Session（可选，分组多个 Trace）
  └── Trace（一次请求/回合）
       └── Observation（Trace 内的步骤）
```

### Observation 类型（10 种）

| 类型         | 用途                 | LLM 特有数据                           |
| ------------ | -------------------- | -------------------------------------- |
| `generation` | AI 模型生成          | model, tokens, cost, prompt/completion |
| `span`       | 通用工作单元         | —                                      |
| `event`      | 时间点事件           | —                                      |
| `agent`      | 使用工具的决策实体   | —                                      |
| `tool`       | 单个动作（API 调用） | —                                      |
| `chain`      | 步骤间链接           | —                                      |
| `retriever`  | 数据检索             | —                                      |
| `evaluator`  | 质量评估             | score, reasoning                       |
| `embedding`  | 嵌入生成             | model, tokens, cost                    |
| `guardrail`  | 内容安全检查         | blocked, reason                        |

### 关键设计

- 单表存储 Observation，每行包含 Trace 级属性副本（查询优化）
- Scoring 独立于 Observation，可附加到 Trace 或 Observation
- 自托管 Docker 部署，不适合嵌入桌面应用

### 值得借鉴

- Observation 类型分类法
- `generation` 类型的 LLM 特有字段
- 层级嵌套（Observation 可包含 Observation）

---

## 3. Arize Phoenix

**来源：** [Arize-ai/phoenix](https://github.com/Arize-ai/phoenix)
**技术栈：** Python (FastAPI) + React，SQLite/PostgreSQL

### 数据模型

```
Session（多轮对话）
  └── Trace（单次请求，共享 trace_id）
       └── Span（工作单元，parent_id 树结构）
```

### OpenInference Span Kind

- `LLM` / `CHAIN` / `AGENT` / `TOOL` / `RETRIEVER` / `EMBEDDING`
- `RERANKER` / `GUARDRAIL` / `EVALUATOR` / `UNKNOWN`

### 关键属性

- `llm.model_name`, `llm.provider`, `llm.invocation_parameters`
- `llm.input_messages`, `llm.output_messages`
- `llm.token_count.prompt`, `llm.token_count.completion`
- `tool.name`, `tool.description`
- `session.id`

### 可视化

- Trace 树视图（可折叠 Span）
- 时间线条形图
- 每 Span 的 input/output 检查
- Session 级对话视图

---

## 4. Minds Agent Trace 设计建议

### 核心数据模型

```rust
// crates/agent-trace/

pub struct Trace {
    pub id: TraceId,              // UUID v7
    pub session_id: Option<SessionId>,
    pub title: Option<String>,
    pub tags: Vec<String>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub status: TraceStatus,      // Running | Completed | Failed | Cancelled
}

pub struct Span {
    pub id: SpanId,               // UUID v7
    pub trace_id: TraceId,
    pub parent_id: Option<SpanId>,
    pub kind: SpanKind,
    pub name: String,
    pub status: SpanStatus,       // Ok | Error | Unset
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub input: Option<SpanContent>,
    pub output: Option<SpanContent>,
    pub attributes: SpanAttributes,
    pub events: Vec<SpanEvent>,
    pub error: Option<SpanError>,
}

pub enum SpanKind {
    Agent,
    Generation(GenerationAttrs),  // provider, model, tokens, cost
    Tool(ToolAttrs),              // tool_name, exit_code, is_error
    Approval(ApprovalAttrs),      // tool_name, approved, wait_duration
    Retriever(RetrieverAttrs),
    Chain,
    Embedding(EmbeddingAttrs),
    Guardrail,
    Evaluator(EvaluatorAttrs),
    Event,
}
```

### 存储：SQLite

```sql
CREATE TABLE traces (
  id TEXT PRIMARY KEY,
  session_id TEXT,
  title TEXT,
  tags TEXT,            -- JSON array
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  status TEXT NOT NULL DEFAULT 'running'
);

CREATE TABLE spans (
  id TEXT PRIMARY KEY,
  trace_id TEXT NOT NULL REFERENCES traces(id),
  parent_id TEXT,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'unset',
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  input TEXT,           -- JSON or reference key
  output TEXT,
  attributes TEXT NOT NULL,  -- JSON, kind-specific
  events TEXT DEFAULT '[]',
  error_type TEXT,
  error_message TEXT
);

CREATE TABLE span_content (
  key TEXT PRIMARY KEY,
  content BLOB NOT NULL,
  byte_size INTEGER NOT NULL
);
```

小内容（< 4KB）内联存储；大内容走 `span_content` 引用表。

### UI 布局

1. **Trace 列表**（左侧）— 按时间排序，按 session 分组，显示标题/时长/状态/token 摘要
2. **瀑布时间线**（中央）— 水平条形图，按 parent_id 嵌套，按 kind 着色
3. **Span 详情面板**（右侧）— 名称/kind/时长/input/output/attributes/events/error
4. **摘要栏**（顶部）— 总时长、总 token、预估成本、各 kind 计数

### 实施阶段

| 阶段        | 内容                                                      | 优先级 |
| ----------- | --------------------------------------------------------- | ------ |
| 1. 核心记录 | Rust 类型 + SQLite + TraceRecorder + OMP translate 层埋点 | P0     |
| 2. 可视化   | Trace 列表 + 瀑布时间线 + Span 详情                       | P1     |
| 3. 丰富化   | Approval span + 内容捕获 + Session 分组 + 搜索            | P2     |
| 4. 分析     | Scoring + 聚合统计 + 对比视图 + 自动清理                  | P3     |

### 与现有代码的集成

Trace 系统**补充**而非替换现有 `ConversationState` reducer。`TraceRecorder` 由同一个 `RuntimeEvent` 流驱动，与对话视图并行消费事件。
