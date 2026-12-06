# 代码智能与工具分发：Serena · Composio · ast-grep · tree-sitter · esbuild

> 这一组是"给 Agent 更好用的手脚"。与上一组（上下文）互补：
>
> | 项目            | 提供的能力                               |
> | --------------- | ---------------------------------------- |
> | **Serena**      | LSP 驱动的符号级读写（改名、引用、移动） |
> | **Composio**    | 1000+ 预认证第三方工具的会话化分发       |
> | **ast-grep**    | 结构化代码搜索与改写（AST 模式）         |
> | **tree-sitter** | 增量解析底座（前两者都建在它上面）       |
> | **esbuild**     | 极快的打包/转译（构建与插件沙箱的参考）  |
>
> 证据等级：【本机】已克隆并读源码/文档；【公开】官方 README。

---

## 一、Serena：把 IDE 的符号理解给 Agent

> `oraios/serena` · Python · MIT · 【本机】

### 1.1 它解决什么

文档第一句就把定位说清了：

> Serena provides essential **semantic code retrieval, editing, refactoring and debugging tools** that are akin to an IDE's capabilities, operating **at the symbol level** and exploiting relational structure.

换句话说：**不要用文本操作去改代码，用符号操作**。

它给出的 agent 自述引用很直白：

> "…gives me the missing IDE-level understanding of symbols, references, and refactorings, turning **fragile text surgery** into calmer, faster, more confident code changes."

"fragile text surgery"（脆弱的文本手术）正是当前大多数 Agent 改代码的真实写照。

### 1.2 技术核心

| 层       | 做法                                                   |
| -------- | ------------------------------------------------------ |
| 语言理解 | **LSP**（Language Server Protocol），而不是自建解析器  |
| 操作粒度 | 符号：定义、引用、调用层级、重命名、移动               |
| 接口     | MCP server（`server.json`），另提供 CLI 与 REPL 式接口 |
| 扩展     | 可配置语言服务器（每种语言接自己的 LS）                |

关键判断：**它不复刻每种语言的语义分析，而是复用社区已有的语言服务器**。这是一个极大的杠杆 —— 支持一门新语言只需要配置一个 LSP，而不是写一个解析器。

### 1.3 与 Aider Repo Map / codebase-memory-mcp 的区别

|      | Repo Map       | codebase-memory-mcp      | Serena               |
| ---- | -------------- | ------------------------ | -------------------- |
| 解析 | tree-sitter    | tree-sitter + Hybrid LSP | **纯 LSP**           |
| 产物 | 一次性排名列表 | 持久图（SQLite）         | 实时符号查询         |
| 强项 | 便宜、全景     | 大规模、可查询           | **准确、可写**       |
| 弱项 | 只读、只看名字 | 建库成本                 | 依赖语言服务器可用性 |

> 三者可以叠加：Repo Map 给全景 → Serena 做精确读写 → 图谱做大范围影响分析。

### 1.4 对 Minds 的启示

| 结论                                                               | 落点                                                            | 优先级 |
| ------------------------------------------------------------------ | --------------------------------------------------------------- | ------ |
| **符号级编辑 > 文本编辑**                                          | 若 Minds 自己做编辑工具，优先 LSP；否则用 OMP 已有的 `lsp` 工具 | P1     |
| 复用社区 LSP 而不是自建解析器                                      | `crates/code-intel` 设计原则                                    | P1     |
| "脆弱文本手术"是用户真实痛点，应在 UI 上体现为"预览 + 结构化 diff" | 编辑预览面板（Phase 3）                                         | P1     |

---

## 二、Composio：工具分发的"会话化"

> `ComposioHQ/composio` · 【本机】

### 2.1 它是什么

> Composio gives your AI agents **1000+ pre-authenticated toolkits, per-user sessions, authentication, triggers, and a sandbox**.

它不是"又一个工具库"，而是**工具的分发与认证基础设施**：

| 能力                  | 含义                                          |
| --------------------- | --------------------------------------------- |
| 1000+ toolkits        | 预置的第三方服务动作（GitHub、Slack、Gmail…） |
| **per-user sessions** | 每个用户一个会话，工具带着该用户的凭据        |
| authentication        | OAuth / API key 的托管与刷新                  |
| triggers              | 事件触发（不只是被动调用）                    |
| sandbox               | 隔离执行                                      |

### 2.2 工程结构值得注意

- **SDK monorepo**：`@composio/core`（TS）+ `composio`（Python）+ CLI；
- **provider adapters**：为 OpenAI Agents、Claude Agent SDK、Vercel AI SDK、LangChain 分别适配 —— **同一个工具集，多种 Agent 框架接入**；
- 仓库根有 `harness/`、`install/`、`mise.toml` —— 它把"安装到各家 harness"当作一等公民。

### 2.3 对 Minds 的启示

| 结论                                               | 落点                                                     |
| -------------------------------------------------- | -------------------------------------------------------- |
| 工具应该"带凭据的会话"，而不是"全局配置的 API key" | `crates/tools` 的凭据模型（Phase 4）                     |
| 一个工具集要能适配多个 Runtime                     | 与 Minds 的 Runtime Adapter 同构；工具层应独立于 Runtime |
| triggers 让 Agent 从"被动"变"主动"                 | 自动化工作流（Phase 5）                                  |
| sandbox 是工具执行的默认要求                       | 工具执行层                                               |

> 与 OMP 的关系：OMP 的 MCP 是"协议"，Composio 是"托管服务"。Minds 应支持 MCP，但**不必自建 Composio 式的托管**；可把它当作可选的工具来源。

---

## 三、ast-grep：结构化搜索与改写

> `ast-grep/ast-grep` · Rust · MIT · 【预置工具已确认可用】

### 3.1 核心价值

用**代码结构**（AST 模式）而不是正则来搜索与替换：

```
$A.foo($$$ARGS)   →  匹配任意对象的 foo 调用
```

`$$$ARGS` 这类元变量让模式能表达"任意参数列表"，这是正则做不到的。

### 3.2 为什么对 Agent 重要

| 场景                 | 正则                     | ast-grep             |
| -------------------- | ------------------------ | -------------------- |
| 找所有 `console.log` | 易误伤字符串里的同名文本 | 精确匹配调用表达式   |
| 批量改写 API         | 易破坏语法               | 保证语法合法         |
| 跨文件重构           | 难                       | 支持 glob + 语言感知 |

OMP 已经内置 `ast_grep` 与 `ast_edit`（见 [01](../01-oh-my-pi-runtime.md)）。Minds 不需要重造，**但 UI 应把"结构化改写"作为一等能力呈现** —— 例如在 diff 视图里标注"这是 AST 改写，命中 N 处"。

### 3.3 与 tree-sitter 的关系

ast-grep 建在 tree-sitter 上。tree-sitter 提供**增量解析**：编辑后只重解析变化的部分，这是它能在大仓库上快速响应编辑的根本原因。

> 对 Minds：如果要做实时的代码结构面板（大纲、符号树），tree-sitter 的增量能力是必须的；OMP 的 `ast` crate 已经封装了 50+ 语言语法。

---

## 四、tree-sitter 与 esbuild：两个底座

### 4.1 tree-sitter【公开 + 生态确认】

| 特性         | 意义                                       |
| ------------ | ------------------------------------------ |
| 增量解析     | 编辑后只重算变化区域                       |
| 多语言       | 社区语法数百种                             |
| 错误容忍     | 代码不完整也能产出树（对编辑中的文件关键） |
| 可绑定多语言 | Rust / Python / JS / C 都有                |

Minds 用它做：代码大纲、符号树、语法高亮、结构化搜索。

### 4.2 esbuild【公开】

| 特性             | 意义               |
| ---------------- | ------------------ |
| Go 实现、极快    | 冷启动毫秒级       |
| 单二进制         | 无运行时依赖       |
| 内置 TS/JSX 转译 | 前端构建与插件沙箱 |

对 Minds 的启示不在"用它构建前端"（我们用 Vite），而在**"单二进制、极快、无依赖"这一产品形态**：

- 插件沙箱若要执行用户 JS，可以用 esbuild 先转译再跑；
- 这与 ZCode 的 `node_repl` 宿主、Codex 的 `node_repl` 是同一类需求。

> 结论：esbuild 的**工程哲学**（单一职责、极致速度、零依赖分发）比它的代码更值得抄。

---

## 五、汇总：这一组对 Minds 的价值排序

| 结论                                          | 来源        | 优先级 |
| --------------------------------------------- | ----------- | ------ |
| 符号级编辑优于文本编辑；复用 LSP 而非自建解析 | Serena      | **P1** |
| 结构化改写（AST）应作为一等 UI 能力           | ast-grep    | P1     |
| 工具要"带凭据的会话"，且与 Runtime 解耦       | Composio    | P2     |
| tree-sitter 增量解析是代码面板的基础          | tree-sitter | P2     |
| 单二进制、零依赖、极快的分发形态              | esbuild     | P2     |
| triggers 让 Agent 主动工作                    | Composio    | P3     |

### 明确不做

| 项                   | 原因                               |
| -------------------- | ---------------------------------- |
| 自建语言解析器       | OMP 已封装 tree-sitter + LSP，重复 |
| 自建工具托管平台     | Composio 是可选来源，不是核心      |
| 用 esbuild 替换 Vite | 目标栈已定 Vite；只借鉴哲学        |
