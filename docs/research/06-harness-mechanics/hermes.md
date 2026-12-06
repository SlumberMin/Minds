# Hermes 机制分析

> 对象：本机安装的 Hermes（Nous Research），用户目录 `~/.hermes`。
>
> 证据等级：**【本机】** = 直接读取 `~/.hermes` 下的配置文件与 SQLite 数据库；【推断】= 基于配置结构推断。
> 只读分析，未运行 Hermes，未修改任何文件。配置中的密钥已脱敏。

## 1. 它是什么

Hermes 是一个 Python 实现的 Agent（日志中出现 `run_agent`、`tools.registry`、`agent.auxiliary_client`），带 Web/CLI 双入口与可插拔工具集。它有两处设计值得注意：**会话/记忆用 SQLite + FTS5 做全文检索**，以及**人设文件（SOUL.md）与配置完全分离**。

## 2. 目录与状态资产【本机】

```
~/.hermes/
├── config.yaml              主配置（YAML，全量键见下）
├── SOUL.md                  人设提示词（0 字节 —— 用户未自定义，使用内置默认）
├── auth.json                凭据
├── state.db                 会话与消息的 SQLite 数据库（约 100 KB）
├── sessions.db / memories.db  空的占位库（0 字节）
├── models_dev_cache.json    模型目录缓存
├── skills/                  技能目录（软链到 ~/.agents/skills 共享池 + 本地 officecli）
├── logs/                    agent.log / errors.log
├── desktop-attachments/     桌面端附件
└── .env                     环境变量
```

## 3. 配置模型【本机】

`config.yaml` 的分组结构本身就是一套"Agent 运行时参数白名单"：

| 分组                                                              | 关键字段                                                                                                                                        | 含义                                                                         |
| ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| `model`                                                           | `default` / `provider` / `base_url`                                                                                                             | 单模型指定，provider 可换                                                    |
| `providers` / `fallback_providers` / `credential_pool_strategies` | 空                                                                                                                                              | 预留多 Provider 与凭据池                                                     |
| `toolsets`                                                        | `[hermes-cli]`                                                                                                                                  | **工具集（toolset）而非单个工具**是启用单位                                  |
| `agent`                                                           | `max_turns: 90`、`gateway_timeout: 1800`、`api_max_retries: 3`、`tool_use_enforcement: auto`、`image_input_mode: auto`、`disabled_toolsets: []` | 回合上限、重试、工具使用强制策略                                             |
| `terminal`                                                        | `backend: local`、`timeout: 180`、`persistent_shell: true`、`auto_source_bashrc`、docker/singularity/modal/daytona 镜像                         | **终端后端可插拔**（本地 / Docker / Singularity / Modal / Daytona / Vercel） |
| `web`                                                             | `backend` / `search_backend` / `extract_backend`                                                                                                | 搜索与抓取各自独立选后端                                                     |
| `browser`                                                         | `engine: auto`、`cdp_url`、`inactivity_timeout: 120`、`dialog_policy: must_respond`、`record_sessions`                                          | 浏览器自动化参数，含 CDP 直连                                                |

值得吸收的三点：

1. **toolset 是启用单位**：不是一个个开关工具，而是按场景成组启用。这比逐工具开关更容易做"模式"（编码 / 研究 / 办公）。
2. **终端后端抽象**：同一套工具，执行环境可换本地、容器或云端沙箱。Minds 的 `crates` 也应保留这层抽象，避免把"本机 PTY"写死。
3. **浏览器有独立生命周期参数**：`inactivity_timeout`、`dialog_policy`、`record_sessions` —— 浏览器不是一次性调用，而是有状态的会话资源。

## 4. 会话与记忆：【SQLite + FTS5】【本机】

`state.db` 的表结构（只读查询）：

| 表                     | 关键列                                                                                                                                         | 说明                                                                                               |
| ---------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `sessions`             | `id, source, user_id, model, model_config, system_prompt, parent_session_id, started_at, ended_at, end_reason, message_count, tool_call_count` | 会话元数据；`parent_session_id` 支持父子（分叉/子代理）；`system_prompt` 随会话落库                |
| `messages`             | `id, session_id, role, content, tool_call_id, tool_calls, tool_name, timestamp, token_count, finish_reason, reasoning, reasoning_content`      | 消息表，**含 reasoning 与 reasoning_content 两列**、`token_count`、`tool_call_id` 用于工具调用关联 |
| `messages_fts`         | `content`（FTS5 虚拟表）                                                                                                                       | 消息全文索引                                                                                       |
| `messages_fts_trigram` | 同上（trigram 分词）                                                                                                                           | **trigram 索引**，用于中文/子串检索                                                                |

设计要点：

- **检索是一等公民**：普通 FTS5 + trigram 双索引同时存在。trigram 索引让中文这种无空格语言与子串匹配可用，`messages_fts` 则负责词级检索。任何做"历史会话检索"的产品都该抄这个组合。
- **reasoning 与 content 分列**：思考内容单独存储，可单独开关是否回放给模型，不必解析文本。
- **token_count 落库**：每条消息记录 token 数，统计与压缩预算无需重算。
- **system_prompt 随会话保存**：恢复会话时能还原当时的人设，避免"用今天的人格重放昨天的对话"。

> 对比：OMP 用 JSONL 树形结构（见 `01-oh-my-pi-runtime.md`），Hermes 用关系库。两者取舍清晰 —— JSONL 适合追加与分叉，SQLite 适合检索与统计。Minds 若要支持"跨会话搜索"，需要一层索引（可参考 [R1](../05-tech-debt-and-risks.md) 的隔离策略）。

## 5. 人设分层【本机 + 推断】

- `SOUL.md` 是**独立的**人设文件，与 `config.yaml` 分开。本机为 0 字节，说明"未自定义就走内置默认"。
- 这一点与 WorkBuddy 的 SOUL / IDENTITY / USER / MEMORY 四文件形成同一族做法（见 [workbuddy.md](workbuddy.md)）：**人设、身份、用户画像、长期记忆各占一个文件**，而不是塞进一个巨大的 system prompt。
- 对 Minds 的意义：Agent 定义（OMP 的 `.omp/agents/*.md`）本身已经是文件即定义；可以把"人设/用户画像/长期记忆"作为**独立可编辑层**暴露在 UI 中，而不是让用户去改 JSONL 或 YAML。

## 6. 工具与依赖加载【本机日志 + 推断】

`logs/agent.log` 显示：

```
tools.registry: Could not import tool module tools.browser_dialog_tool: No module named 'websockets'
tools.lazy_deps: Lazy-installing edge-tts==7.2.7 for feature 'tts.edge'
agent.auxiliary_client: Auxiliary Nous client unavailable ... marking nous unhealthy for 60s
```

三条可吸收的工程实践：

1. **工具按需懒安装依赖**（`tools.lazy_deps`）：某个工具第一次被用到时才装它的第三方依赖，避免启动时安装一大堆可选包。Minds 的插件体系应允许声明 `dependencies`，由宿主按需安装。
2. **工具导入失败只降级不崩溃**：缺少 `websockets` 只让该工具不可用，Agent 继续运行。
3. **辅助模型（auxiliary）健康标记**：某个 provider 的辅助调用失败后标记 unhealthy 60 秒，期间跳过。这是"多 Provider 降级"的具体实现。

## 7. 对 Minds 的启示

| #   | 启示                                        | 落点                                                                 |
| --- | ------------------------------------------- | -------------------------------------------------------------------- |
| 1   | 会话检索用 SQLite + FTS5（含 trigram）      | `crates/session-index`（Phase 2），作为只读索引层，不改 OMP 原始文件 |
| 2   | toolset 作为启用单位                        | Agent / Harness 配置（Phase 3），与 OMP 的 `--tools` 映射            |
| 3   | 终端/浏览器后端抽象                         | `crates/runtime` 的能力抽象，不要写死本机 PTY                        |
| 4   | 人设 / 用户画像 / 长期记忆分层成文件        | 工作区设置页（Phase 3），编辑器直改 Markdown                         |
| 5   | 工具依赖懒安装 + 导入失败降级               | 插件加载器设计（Phase 4）                                            |
| 6   | reasoning 与 content 分列、token_count 落库 | 会话视图与统计（Phase 2 / 4）                                        |
