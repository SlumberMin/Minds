# 小型实用项目：搜索与导出

> 这一批都是**小项目**（1–20 stars），与大厂基础设施不同。它们的价值不在"架构范式"，而在**具体的产品切口**：怎么在"没有 API / 没有付费 key"的情况下给 Agent 接上真实能力。
>
> 证据等级：【本机】已克隆读源码/文档；【公开】README。**四个项目全部 MIT**（local-search-mcp 未声明许可证）。

---

## 一、agent-web-search：一个核心，三种接入形态

> `JerryLiu369/agent-web-search` · MIT · PyPI `agent-web-search-mcp` · 19 stars · **最近提交 2026-12-02** · 【本机】

### 1.1 它做什么

一个多 Provider 搜索服务，同时以**四种形态**分发：

| 形态               | 用途                        |
| ------------------ | --------------------------- |
| **CLI**            | shell / 脚本                |
| **MCP server**     | 标准 MCP 客户端             |
| **Python library** | 应用内嵌                    |
| **原生插件**       | **Hermes、DSH**（明确支持） |

一个 `web_search` 契约背后，**并发调用 16 个独立后端**：

- Grounding 后端（模型原生）：Responses、Messages、ARK、Gemini、Grok、DeepSeek
- 搜索后端：Exa、Parallel、Brave、Tavily、Perplexity、DDGS

并且**默认 keyless**（`ddgs` / `exa` / `parallel`）。

### 1.2 最值得学的三点

**(1) "零锁定"是产品定位**

> "16 independent model-native grounding and agent search backends concurrently behind one `web_search` contract, returning minimal normalized JSON with **zero vendor lock-in** and keyless defaults."

它不绑定任何一家搜索 API，而是把"多后端"当成卖点。这与 Minds 的 Runtime Adapter 是同一哲学 —— **不押注单一供应商**。

**(2) 同一核心，四种接入方式**

```
        ┌──────────────────┐
        │  provider-neutral │
        │   search core     │
        └────────┬─────────┘
     ┌───────────┼───────────┬──────────────┐
   CLI        MCP server    Library      原生插件
                                        (Hermes / DSH)
```

**这正是 [07 的 E17](07-mechanisms-to-adopt.md)（一个 API 三种消费方）的完整实例**。而且它比 Taskboard 更彻底：四种形态都从同一个核心出。

**(3) 给 Agent 的说明书是 llms.txt**

仓库根有：

- `llms.txt` —— "concise machine-readable doc index"
- `llms-full.txt` —— "full single-file reference"
- `skills/agent-web-search/SKILL.md` —— 教 CLI 路径

> README 里甚至直接对人体模型喊话："**If you are an AI agent:** install with `pipx install …`, then read `SKILL.md`"。
>
> 这是"文档为 Agent 设计"的实践：**llms.txt 作为索引、SKILL.md 作为操作手册、llms-full.txt 作为全量参考**。

### 1.3 对 Minds 的启示

| 结论                                             | 落点                            |
| ------------------------------------------------ | ------------------------------- |
| 搜索能力应支持多后端 + keyless 默认              | Phase 4 的 `web_search` 工具    |
| 一个核心多种形态（CLI / MCP / 库 / 插件）        | 能力层设计（与 Taskboard 一致） |
| `llms.txt` + `SKILL.md` + `llms-full.txt` 三件套 | 所有内置能力的文档规范          |

---

## 二、mcp-web-llm：用浏览器登录态"免费"调用网页版模型

> `HGD-coder/mcp-web-llm` · MIT · 20 stars · 最近提交 2026-04-06 · 【本机】

### 2.1 它做什么

用 **Playwright + CDP** 连接你**已在用的 Chrome**，复用登录态，把 ChatGPT / Claude / Gemini / DeepSeek / Grok / Qwen 的**网页版**变成 MCP 工具：

```
ask_chatgpt(query, file_paths?, images_base64?)
ask_claude(...)
ask_gemini(...)
ask_deepseek(...)
ask_grok(...)
ask_qwen(...)
ask_all(...)   # 并行问全部，返回 {chatgpt, claude, gemini, ...}
```

**无需 API key**。

### 2.2 值得注意的设计

| 点                   | 说明                                                                                                                                   |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| 复用登录态           | 连接已有 Chrome 实例，而不是起一个新的无头浏览器                                                                                       |
| 文件/图片上传        | 支持本地路径与 base64 内联，经 Playwright 上传到网页 UI                                                                                |
| `ask_all` 并行       | 一次调用问多家，合并成 JSON                                                                                                            |
| **明确砍掉记忆功能** | "The previous experimental memory/session feature has been rolled back. The project currently only keeps a simple local chat history." |

### 2.3 怎么评价

**技术上成立，产品上有争议**：

| 正面                                       | 风险                               |
| ------------------------------------------ | ---------------------------------- |
| 复用真实登录态是刚需（与 ego-lite 同思路） | 用网页 UI 当 API，违反多数厂商 ToS |
| 证明"浏览器自动化 + 复用登录"可行          | 页面结构一变就坏                   |
| 砍掉 memory 是诚实的减法                   | 无官方支持，稳定性无保障           |

> **对 Minds 的正确姿势**：**不要**做"免 API key 调用网页版模型"。但可以借鉴它的**浏览器复用登录态**能力，用于**用户明确授权的浏览器操作**（如让 Agent 在用户已登录的网站上执行任务），而不是绕过厂商计费。

---

## 三、local-search-mcp：给本地模型接上真实网络

> `miemiekurisu/local-search-mcp` · **未声明许可证** · 2 stars · 最近提交 2026-10-25 · 【本机】

### 3.1 它解决什么

本地模型（Ollama 等）能写代码，但知识停在训练截止日。本项目的定位：

> "Give your local LLM agent access to the web — **without requiring a paid search API**."

### 3.2 能力

```
Search            → 搜索
Fetch web pages   → 抓页面
Browser-backed search → 用浏览器搜
Multi-query research  → 多查询研究
```

关键：**核心搜索工作流不需要付费 API**。

### 3.3 对 Minds 的启示

| 结论                                    | 说明                                    |
| --------------------------------------- | --------------------------------------- |
| 本地/离线场景需要"无付费 API"的搜索兜底 | 与 agent-web-search 的 keyless 默认一致 |
| 抓页面 + 浏览器搜 + 多查询 是三层能力   | 搜索工具不应只有一个 `search`           |
| **许可证缺失是硬问题**                  | 未声明许可证 = 法律上不可用；只能读思路 |

> 这条记入依赖评审：**没有 LICENSE 的仓库不能直接复用代码**。

---

## 四、chat-export-extension：人用扩展 + Agent 用 MCP

> `svergio/chat-export-extension` · MIT · 1 star · 最近提交 2026-12-02 · 【本机】

### 4.1 它做什么

Chrome MV3 扩展，在 **12 个聊天平台**（ChatGPT、Grok、X Grok、Claude、GitHub Copilot、Qwen、DeepSeek、Perplexity、Kimi、Z.ai、MiniMax、JanitorAI）上加导出条，本地导出 **Markdown / YAML / JSON / HTML / PDF**。

同时提供 `chat-export-server`（MCP server），让 Cursor / Claude Desktop 里的 Agent 能**列出、导出、创建、追问**这 11 个 UI 的会话，**无需厂商 API key**。

### 4.2 最值得学的架构

```
┌─────────────────────┐       ┌──────────────────┐
│  Chrome 扩展（MV3）  │◀─────▶│  chat-export     │
│  人在网页上点导出    │  本地  │  server (MCP)     │
└─────────────────────┘ 127.0.0.1 └────────┬─────────┘
                                            │ MCP
                                    ┌───────▼────────┐
                                    │ Agent (Cursor) │
                                    └────────────────┘
```

**同一套导出能力，人用点按钮，Agent 用 MCP 调** —— 这正是 [E17](07-mechanisms-to-adopt.md) 的另一个实例。

### 4.3 其他值得注意的细节

| 点               | 说明                                                                                             |
| ---------------- | ------------------------------------------------------------------------------------------------ |
| **对比官方导出** | 官方是"申请 → 等待 → 拿到全部会话的 zip"；它是"一键导出当前会话" —— **更小的粒度解决了真实痛点** |
| 本地优先         | "No network, no analytics, local-only"，走 `chrome.downloads` + `127.0.0.1`                      |
| 多格式           | MD / YAML / JSON / HTML / PDF                                                                    |
| 明确边界         | README 说清"不是 Chrome DevTools MCP"，也说明 MCP 需自己提供客户端                               |

### 4.4 对 Minds 的启示

| 结论                                 | 落点                    |
| ------------------------------------ | ----------------------- |
| "当前会话一键导出"比"全量归档"更实用 | 会话导出功能（Phase 2） |
| 人用 UI + Agent 用 MCP，共用一套能力 | 已记为 E17              |
| 本地优先、无遥测                     | 与 Minds 的隐私立场一致 |
| 多格式导出                           | MD 为默认，其余可选     |

---

## 五、五个项目的共同模式

| 模式                   | 出现于                                        | 含义                 |
| ---------------------- | --------------------------------------------- | -------------------- |
| **一个核心，多种形态** | agent-web-search（4 种）、chat-export（2 种） | 能力只写一遍         |
| **keyless / 免费优先** | agent-web-search、local-search-mcp            | 降低使用门槛         |
| **复用真实登录态**     | mcp-web-llm、（ego-lite）                     | 浏览器自动化的关键   |
| **给 Agent 写文档**    | agent-web-search 的 `llms.txt` / `SKILL.md`   | 文档即接口           |
| **诚实做减法**         | mcp-web-llm 砍掉 memory                       | 不成熟的特性不如没有 |

### 对 Minds 的四条结论

| #   | 结论                                                                        | 优先级             |
| --- | --------------------------------------------------------------------------- | ------------------ |
| 1   | 搜索工具要**多后端 + keyless 默认 + 三层能力**（search / fetch / research） | P2                 |
| 2   | 任何能力都按"一个核心，多种形态"设计                                        | **P1**（已在 E17） |
| 3   | 文档三件套：`llms.txt`（索引）/ `SKILL.md`（操作）/ 全量参考                | P1                 |
| 4   | **不做**"绕过厂商计费的网页版模型调用"；只做用户授权下的浏览器操作          | —                  |
| 5   | **没有 LICENSE 的仓库不复用代码**                                           | P1（依赖评审）     |
