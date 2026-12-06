# 上下文工程工具箱：Aider Repo Map · LLMLingua · 代码库图谱 · 文档检索

> 这一篇覆盖四个"给模型喂对上下文"的项目。它们解决的是同一个问题的不同切面：
>
> | 项目                    | 切面       | 一句话                                         |
> | ----------------------- | ---------- | ---------------------------------------------- |
> | Aider Repo Map          | 仓库结构   | 用 PageRank 挑出"最该知道的定义"塞进预算       |
> | LLMLingua / LLMLingua-2 | 提示词压缩 | 用小模型删掉非必要 token，最高 20×             |
> | codebase-memory-mcp     | 代码图谱   | 把仓库建成可查询的图（Cypher），而不是逐文件读 |
> | context7                | 外部文档   | 给 Agent 按版本拉取最新文档，避免幻觉 API      |
>
> 证据等级：**【本机】** = 已克隆源码并读实现；【公开】 = 官方 README/文档。所有克隆基线见 `.research/`。

---

## 一、Aider Repo Map

> `Aider-AI/aider` · `aider/repomap.py`（867 行）· Apache-2.0 · 【本机】

### 1.1 它做什么

把整个仓库"形状"压缩进一个 token 预算内：只列**定义**（函数/类签名），不列实现。配合 tree-sitter 解析 50+ 语言，用**个性化 PageRank** 决定哪些定义值得出现。

### 1.2 算法四步（源码核实）

**第一步：用 tree-sitter 抽 `def` 与 `ref`**

`get_tags()` 跑 tree-sitter 查询，产出 `Tag(kind="def"|"ref", name, ...)`。`defines[ident]` 记录谁定义了它，`references[ident]` 记录谁引用了它。

**第二步：构造引用图 + 加权（`repomap.py:471-520`）**

```python
mul = 1.0
is_snake = ("_" in ident) and any(c.isalpha() for c in ident)
is_kebab = ("-" in ident) and any(c.isalpha() for c in ident)
is_camel = any(c.isupper() for c in ident) and any(c.islower() for c in ident)
if ident in mentioned_idents:      mul *= 10     # 用户/chat 提到过
if (is_snake or is_kebab or is_camel) and len(ident) >= 8:
                                    mul *= 10     # 长得像真标识符
if ident.startswith("_"):           mul *= 0.1    # 私有
if len(defines[ident]) > 5:         mul *= 0.1    # 到处都有定义 → 低价值
# 引用者在 chat 文件里 → ×50
if referencer in chat_rel_fnames:   use_mul *= 50
num_refs = math.sqrt(num_refs)                    # 高频引用做平方根衰减
G.add_edge(referencer, definer, weight=use_mul * num_refs, ident=ident)
```

这五个系数就是"什么样的代码重要"的显式表达：

| 系数                       | 含义                     |
| -------------------------- | ------------------------ |
| 被提及 ×10                 | 对话上下文优先           |
| 命名像标识符且 ≥8 字符 ×10 | 过滤 `i`、`x` 这类噪音   |
| 下划线开头 ×0.1            | 私有实现不该进地图       |
| 定义处 >5 ×0.1             | 到处重名的通用名价值低   |
| 引用者在 chat 中 ×50       | **当前工作的文件最重要** |
| `sqrt(num_refs)`           | 防高频词垄断             |

**第三步：个性化 PageRank**

```python
personalize = 100 / len(fnames)   # 默认每文件 1/N
# chat_fnames 中的文件 +personalize
# mentioned_fnames 命中的文件 max(current, personalize)
# 路径组件命中 mentioned_idents 的文件 +personalize
ranked = nx.pagerank(G, weight="weight", personalization=personalization, dangling=personalization)
```

然后**把每个源节点的 rank 按其出边权重分配给目标定义**，得到 `ranked_definitions[(file, ident)]`。

**第四步：按预算裁剪（`repomap.py:576+`）**

- 默认 `max_map_tokens` 由用户配置；**chat 里没有文件时**预算乘 `map_mul_no_files=8`（`repomap.py:56`），上限是 `context_window - 4096`。
- 按 rank 从高到低取，直到 token 预算用尽。
- `chat_dir` 里的文件**不重复进地图**（它们本来就在上下文里）。

### 1.3 对 Minds 的价值

| 结论                                   | 落点                                |
| -------------------------------------- | ----------------------------------- |
| "仓库形状"是低成本高回报的上下文       | `crates/repo-map`（Phase 3 工作台） |
| 权重系数是产品决策，应当可配           | 暴露为设置项，而不是硬编码          |
| 无 chat 文件时放大预算（×8）是聪明做法 | 新会话/空上下文时给更全景的地图     |
| tree-sitter 抽 def/ref 可复用          | 与 `ast-grep` 共用解析层            |

> 注意：Repo Map 的弱点是**只用名字与引用关系**，不理解语义。下面 codebase-memory-mcp 走的是另一条路。

---

## 二、LLMLingua / LLMLingua-2

> `microsoft/LLMLingua` · MIT · 【本机】克隆核实版本与论文

### 2.1 三代方法的区别

| 方法              | 原理                                                                                    | 声称效果                                   |
| ----------------- | --------------------------------------------------------------------------------------- | ------------------------------------------ |
| **LLMLingua**     | 用小模型（GPT2-small / LLaMA-7B）算 token 困惑度，删掉低信息量 token                    | 最高 **20×** 压缩，性能损失很小            |
| **LongLLMLingua** | 缓解长上下文"lost in the middle"，面向 RAG                                              | 用 **1/4 token** 让 RAG 提升最高 **21.4%** |
| **LLMLingua-2**   | **数据蒸馏**：用 GPT-4 标注哪些 token 该保留，训练 BERT 级编码器做 token 分类；任务无关 | 比 LLMLingua **快 3–6×**，跨域更稳         |

### 2.2 LLMLingua-2 为什么重要

原始 LLMLingua 的问题是**每压缩一次都要跑一遍小模型的前向**，在长上下文上延迟很高，而且"删 token"会破坏语法结构。

LLMLingua-2 的做法把问题转成**token 级二分类**：

- 训练数据由 GPT-4 蒸馏（保留/删除的标注）；
- 编码器是 BERT 级别（小、快）；
- 输出是"保留哪些 token"，**不做生成**，所以不会引入幻觉文本；
- 任务无关，所以不需要针对每种任务调参。

这是"压缩提示词"里最工程化的路线：**把生成式问题降级为分类问题**。

**源码核实（`llmlingua/prompt_compressor.py:69-124`，v0.2.3）**：LLMLingua-2 已合并进同一个 `PromptCompressor` 类，不是独立包：

```python
PromptCompressor(
    model_name="microsoft/llmlingua-2-xlm-roberta-large-meetingbank",
    use_llmlingua2=True,
)
```

默认 `model_name` 仍是 `NousResearch/Llama-2-7b-hf`（LLMLingua 一代路线），要显式换模型才走二代。也就是说：**同一套 API，两代实现**。这对 Minds 有直接启示 —— 压缩策略应当是**可切换的实现**，而不是写死一种。

### 2.3 对 Minds 的价值与风险

| 价值                               | 风险                                       |
| ---------------------------------- | ------------------------------------------ |
| 历史消息、工具输出、检索结果都能压 | 压缩后**不可逆**，原文必须保留可回查       |
| 20× 意味着 1M 上下文能塞 20M 内容  | 延迟/质量权衡依赖具体模型，需实测          |
| token 分类方法不引入幻觉           | 中文/CJK 的 token 边界与英文差异大，需验证 |

> **Minds 的正确姿势**：不要把它当成"默认开启的压缩"。它是**可选的一层**，且必须满足三条：
> 1. 原文永久保留（只读索引 + 可回查）；
> 2. 压缩结果标注"已压缩 + 压缩比"；
> 3. 可一键展开原文。
>
> 这与 OMP 的 `compact` 是互补而非替代：OMP 做的是**会话级摘要**，LLMLingua 做的是**文本级删减**。

---

## 三、codebase-memory-mcp

> `DeusData/codebase-memory-mcp` · 【公开】README + 【本机】克隆规模核实

### 3.1 它做什么

把代码库建成**持久知识图谱**，让 Agent 查询结构而不是逐文件读。

| 项       | 事实                                                               |
| -------- | ------------------------------------------------------------------ |
| 实现     | **纯 C**，无语言运行时、无 Docker                                  |
| 解析     | 内置 **164 个 tree-sitter 语法**                                   |
| 类型解析 | "Hybrid LSP"（Python / TS / Java / Go / C/C++ / Rust / Ruby）      |
| 存储     | SQLite，默认 `~/.cache/codebase-memory-mcp/`，`CBM_CACHE_DIR` 可改 |
| 内存策略 | RAM-first + LZ4 压缩 + 结束时单次落盘                              |
| 接口     | **17 个 MCP 工具**，也可 `cli <tool>` 独立运行                     |

### 3.2 图模型（可直接借鉴）

| 节点                                                                 | 边                                                                                  |
| -------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `Project` `File` `Function` `Class` `Route` `Image` `EnvVar` `Chart` | `CALLS` `IMPORTS` `HTTP_CALLS` `SPAWNS` `DEPLOYS` `CONFIGURES` `OVERRIDE` `CROSS_*` |

再加相似度索引：`SIMILAR_TO` / `SEMANTICALLY_RELATED`（内置 embedding，无需 API key）。

关键设计：**它不只索引代码，还索引基础设施与文档** —— Dockerfile / Compose / K8s / Helm / Terraform / Ansible / Make / CI，以及 Markdown / reST / AsciiDoc / PDF。

### 3.3 查询能力

`query_graph` 支持 **Cypher 式只读查询**。加上 `trace_path`（调用链）、`detect_changes`（改动影响）、`get_architecture`、`manage_adr`（架构决策记录）。

### 3.4 基准（README 自述，Apple M3 Pro）

| 项                         | 数字                                                   |
| -------------------------- | ------------------------------------------------------ |
| Linux kernel 全量索引      | 3 分钟 / 28M LOC / 75K 文件 → **4.81M 节点、7.72M 边** |
| Django 全量索引            | ~6 秒                                                  |
| Cypher 查询                | **<1 ms**                                              |
| 死代码检测                 | ~150 ms                                                |
| 预印本（arXiv 2603.27277） | token 用量低 **10×**、工具调用少 **2.1×**              |

### 3.5 对 Minds 的价值

| 结论                                 | 落点                             |
| ------------------------------------ | -------------------------------- |
| "查询结构"比"读文件"省一个数量级     | `crates/code-graph`（Phase 3–4） |
| 图模型含基础设施与文档，不止代码     | 与 OMP 的 LSP/ast 能力互补       |
| Cypher 只读查询是很自然的 Agent 接口 | 设计成工具，而不是让模型写 SQL   |
| 纯 C + 内置语法 = 无依赖分发         | 与 OMP 原生 Rust 路线一致        |

> 与 Aider Repo Map 的区别：Repo Map 是**每次根据对话动态算一个排名列表**（轻、无需持久化）；codebase-memory-mcp 是**持久图谱 + 查询**（重、一次建库长期用）。两者可以并存：小仓库用 Repo Map，大仓库用图谱。

---

## 四、context7

> `upstash/context7` · MIT · 【本机】克隆核实

### 4.1 它解决什么

模型训练数据里的库文档是旧的，于是会写出已废弃或不存在的 API。context7 的做法：**让 Agent 按需拉取当前版本的官方文档与代码示例**。

### 4.2 两种用法

| 模式             | 机制                                                              |
| ---------------- | ----------------------------------------------------------------- |
| **CLI + Skills** | 安装一个 skill，引导 Agent 用 `ctx7` 命令取文档（**不需要 MCP**） |
| **MCP**          | 注册 Context7 MCP server，Agent 原生调用文档工具                  |

后者是标准 MCP，前者更轻。**同时提供两条路**是很好的产品判断：不想加 MCP 服务器的人也能用。

### 4.3 值得注意的细节

- 包结构里有 `packages/pi` —— 它对 Pi/OMP 系做了适配。说明它把"给各家 harness 做适配"当成常规工作。
- 仓库根有 `skills/`、`rules/`、`plugins/`、`gemini-extension.json` —— **同一个能力同时以 skill / rule / plugin / 扩展四种形态分发**。
- README 的多语言版本有 15 种，说明目标用户是全球开发者。

### 4.4 对 Minds 的价值

| 结论                                   | 落点                      |
| -------------------------------------- | ------------------------- |
| 文档时效性是 Agent 质量的硬约束        | Phase 4 的"文档/知识"工具 |
| 同一个能力应支持 skill 与 MCP 两种接入 | 插件体系设计              |
| 按版本取文档，而不是取"最新"           | 工具接口应接受版本参数    |

---

## 五、四条路线的取舍

| 维度            | Repo Map        | LLMLingua        | codebase-memory-mcp | context7       |
| --------------- | --------------- | ---------------- | ------------------- | -------------- |
| 解决            | 仓库结构        | 文本压缩         | 结构查询            | 外部文档       |
| 成本            | 每次动态算      | 每次推理         | 一次建库            | 每次网络请求   |
| 精度            | 中（名字+引用） | 依赖压缩率       | 高（真实调用关系）  | 高（官方文档） |
| 离线            | 是              | 是（本地小模型） | 是                  | 否             |
| 对 Minds 优先级 | **P1**          | P2（需实测）     | P2                  | P1             |

**推荐顺序**：

1. **先做 Repo Map**（Phase 3）：轻量、无需持久化、对"模型不了解我的仓库"这个高频痛点直接有效。
2. **同时做文档工具**（Phase 4）：接 context7 或同类，解决"模型不知道库的最新 API"。
3. **图谱作为大仓库的升级路径**（Phase 4 之后）：当仓库规模让 Repo Map 的 token 预算不够用时再引入。
4. **LLMLingua 作为可选压缩层**（Phase 5）：必须先有"原文可回查"的基础设施。
