# Oh My Pi (OMP) Runtime 分析

> 研究对象：<https://github.com/can1357/oh-my-pi> · 基线 `ade4d525`（2026-12-06）· 版本 **19.4.6** · 许可证 **MIT**
>
> 核实说明：本文中标 **✔** 的结论由主会话直接阅读源码/官方文档核实；其余为自动化扫描结果，数字为近似值。

## 1. 定位

OMP 是 Pi（`badlogic/pi-mono`）的深度 fork，官方定位是 "A coding agent with the IDE wired in"。它同时是：

- 一个 **CLI 编码 Agent**（TUI 交互 + `omp -p` 单次执行）；
- 一个 **可被其他程序驱动的 Agent Runtime**（RPC / ACP / 进程内 SDK）。

能力规模（README 自述）：60+ 模型 Provider、31 个内置工具、14 个 LSP 操作、28 个 DAP 操作、约 8 万行 Rust 原生层。

## 2. 技术栈与架构

| 层                            | 技术                          | 说明                                                                                        |
| ----------------------------- | ----------------------------- | ------------------------------------------------------------------------------------------- |
| Agent / LLM / 会话 / 协议逻辑 | TypeScript on **Bun ≥ 1.4.4** | 全部业务逻辑在 TS                                                                           |
| 性能原语                      | Rust（N-API addon）           | grep、内嵌 bash 5.3、AST、diff、PTY、桌面控制、tokenizer 等；Rust↔TS 的**唯一边界是 N-API** |

### 2.1 `packages/`（Bun workspaces）

| 包                                                                                                                          | npm 名                      | 职责                                                                                         |
| --------------------------------------------------------------------------------------------------------------------------- | --------------------------- | -------------------------------------------------------------------------------------------- |
| `coding-agent`                                                                                                              | `@oh-my-pi/pi-coding-agent` | **主包**，bin 为 `omp`；CLI + Node SDK；session / modes / tools / mcp / task 等全部域逻辑    |
| `agent`                                                                                                                     | `@oh-my-pi/pi-agent-core`   | Agent 循环与工具调用状态机                                                                   |
| `ai`                                                                                                                        | `@oh-my-pi/pi-ai`           | 多 Provider 流式客户端、凭据级联                                                             |
| `catalog`                                                                                                                   | `@oh-my-pi/pi-catalog`      | 内置模型库与 Provider 描述符                                                                 |
| `natives`                                                                                                                   | `@oh-my-pi/pi-natives`      | N-API 绑定的 TS 侧加载器                                                                     |
| `tui` / `utils` / `omptype` / `wire` / `mnemopi` / `snapcompact` / `stats` / `collab-web` / `browser-relay` / `metaharness` | —                           | 终端 UI、工具库、校验、collab 协议类型、记忆引擎、上下文压缩、统计、协作、浏览器 relay、评测 |

### 2.2 `crates/`（Rust）

`natives`（N-API cdylib，聚合下层 crate）、`shell`（内嵌 bash 引擎）、`builtins`（67 个进程内命令）、`xfs`（并行文件遍历/搜索）、`ast`（tree-sitter / ast-grep）、`edit`、`diff`、`iso`（task 隔离后端）、`voice`、`vfs`、`vcs`、`predict`、`web`。

### 2.3 `sdk/`

`sdk/` **不是 TS SDK**，而是 RPC 协议的客户端实现：`sdk/go`、`sdk/python`、`sdk/rust` 下的 `omp-rpc`，均由 wire schema 生成。TS SDK 就是主包本身。

## 3. 四个入口 ✔

| 入口       | 命令                                                                                | 适用场景                                          |
| ---------- | ----------------------------------------------------------------------------------- | ------------------------------------------------- |
| 交互 TUI   | `omp`                                                                               | 人在终端里用                                      |
| 单次执行   | `omp -p "…"`（`--mode text/json`）                                                  | 无状态单发任务                                    |
| 进程内 SDK | `createAgentSession()` / `SessionManager` / `ModelRegistry` / `discoverAuthStorage` | Bun/Node 宿主直接嵌入                             |
| **RPC**    | **`omp --mode rpc` / `omp --mode rpc-ui`**                                          | **非 Node 宿主、需要进程隔离的程序化驱动**        |
| ACP        | `omp acp`                                                                           | 编辑器集成（Zed 等 Agent Client Protocol 客户端） |

## 4. RPC 协议（Minds 的集成面）✔

权威文档：`docs/rpc.md`（1906 行）；类型定义：`packages/coding-agent/src/modes/rpc/rpc-types.ts`（1051 行）；wire schema：`modes/rpc/wire/rpc-wire.schema.json`（`bun run gen:rpc` 据此生成四种语言的代码）。

### 4.1 传输与握手

- **stdio 上的 NDJSON**，明确不是 JSON-RPC 2.0。stdin 写入命令；stdout 输出 ready、response、事件、UI 请求等。
- 启动先输出 `ready` 帧：`{ protocolVersion: 1, supportedProtocolVersions: [1, 2], maxFrameBytes: 1048576, maxReassembledFrameBytes: 67108864, … }`。
- 客户端应随即发送 `negotiate_protocol { protocolVersion: 2 }`，之后超过 1 MiB 的大帧以 `rpc_chunk`（base64）序列无损分片，重组上限 64 MiB。
- 响应**必须按 `id` 关联**，不能依赖顺序（`bash`、`predict_word` 并发分发）。
- 客户端必须持续读取 stdout，包括关闭 stdin 之后。

### 4.2 帧类型总览

`rpc-types.ts` 共 **107 种帧类型**，按用途分组：

| 分组         | 代表命令                                                                                                                                                                                         |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 提示词       | `prompt` / `steer` / `follow_up` / `abort` / `abort_and_prompt` / 队列操作 / `resume` / `new_session` / `clear_context` / `open_session`                                                         |
| 协议         | `negotiate_protocol`                                                                                                                                                                             |
| 状态         | `get_state` / `get_entries` / `get_tree` / `set_host_tools` / `set_host_uri_schemes` / `set_event_filter` / `set_subagent_subscription` / `get_subagents` / `cancel_subagent` / `steer_subagent` |
| 模型         | `set_model` / `get_available_models` / `get_model_picker` / thinking level                                                                                                                       |
| 队列与上下文 | steering/follow-up/interrupt 模式、`compact`、auto retry、cache warming                                                                                                                          |
| Shell        | `bash`（支持 `excludeFromContext`）/ `abort_bash`                                                                                                                                                |
| 会话         | `switch_session` / `branch` / `fork` / `navigate_tree` / `set_label` / `set_session_name` / `handoff` / `get_session_stats` / `get_session_lease` / `export_html`                                |
| 消息         | `get_messages` / `get_messages_page`（游标分页）                                                                                                                                                 |
| 登录         | `get_login_providers` / `login` / `get_logout_accounts` / `logout`                                                                                                                               |
| 侧问与补全   | `btw` / `btw_cancel` / `get_btw_history` / `predict_word`                                                                                                                                        |

### 4.3 必须遵守的语义

- **`prompt_result` 表示"让出"，`session_settled` 才表示"真正结束"**。后台 bash / 异步 task 可能之后再次唤醒 Agent。宿主判断"一轮对话结束"要用 `sessionSettled` / `get_state.isSettled`。
- **模型恢复失败时 fail-closed**：恢复的会话若保存的模型不可用，`open_session` / `switch_session` 返回可恢复的命令错误，不会把对话偷偷发给别的模型。
- **`open_session` 为 GUI 宿主设计**：传入 `sessionDir` + 宿主自己的 `sessionId`，无论会话是否已存在都用同一条命令绑定。
- **`get_messages_page`** 提供稳定游标分页，失败带机器可读 `code`（`session_busy` / `stale_cursor`），无需匹配错误文本。
- **`set_event_filter { messageUpdates: "delta" }`** 把全量重发的 `message_update` 改成增量，避免长会话下的二次方流量。
- **`get_session_lease`** 查询哪些会话正被运行中的 omp 持有，用于避免与终端里的 omp 同时 attach 同一会话。
- 未知事件类型必须容忍。

### 4.4 Extension UI 子协议 ✔

`--mode rpc-ui` 下，需要人来回答的交互以 `extension_ui_request` 帧发出，宿主用 `extension_ui_response` 回答：

| method                                                                             | 载荷                                                 | 用途                                                                           |
| ---------------------------------------------------------------------------------- | ---------------------------------------------------- | ------------------------------------------------------------------------------ |
| `select`                                                                           | `title` / `options` / `optionDetails` / 多选相关字段 | 选择、**工具审批**                                                             |
| `confirm`                                                                          | `title` / `message`                                  | 确认                                                                           |
| `input`                                                                            | `title` / `placeholder` / `secret?`                  | 文本输入                                                                       |
| `editor`                                                                           | —                                                    | 多行编辑                                                                       |
| `ask`                                                                              | `questions[]`（选项、多选、推荐项）                  | 结构化提问（需 `set_ask_dialog` 开启）                                         |
| `form`                                                                             | `html`                                               | **`ask` 工具的完整 HTML 表单**，宿主必须整体渲染并提交 `data`，否则必须 cancel |
| `cancel`                                                                           | `targetId`                                           | 运行时撤回请求                                                                 |
| `notify` / `setStatus` / `setWidget` / `setTitle` / `set_editor_text` / `open_url` | —                                                    | 单向展示类，无需回答                                                           |

`--no-ui` 让需要 UI 的交互 fail-closed（扩展对话框取默认值）。

### 4.5 工具审批的真实形状 ✔

这是整个集成里**唯一一处半结构化契约**，必须精确理解：

- OMP 的审批模型：每个工具声明 `read` / `write` / `exec` 三档 tier；模式 `always-ask` / `always-ask-cached` / `write` / `yolo`（**默认 yolo**），可用 `--approval-mode` 覆盖；`tools.approval.<tool>: allow|deny|prompt` 可按工具覆盖。
- 在 RPC 模式下，**工具审批不是独立的帧类型**，而是一个 `method: "select"` 的 `extension_ui_request`：
  - `title` 首行为 `Allow tool: <工具名>`，其后是工具详情行；
  - `options` 为 `Approve`、`Approve <工具> for this session`（仅模式触发的提示提供）、`Deny`；"ask and remember" 模式下还会出现 `Approve File` / `Approve Directory` 等授权选项。
- 这是 `docs/approval-mode.md` 明文记载的行为（"RPC, ACP, and other hosts without an approval dialog get a select with the same choices and the full details"），**不是解析终端输出**；但它是靠标题文本识别的弱契约。
- 没有交互 UI 时，需要审批的工具调用直接失败（fail-closed）。

> 对 Minds 的约束：审批识别逻辑只能存在于 OMP 适配器的**单一模块**中，并用针对锁定 Runtime 版本的契约测试保护。详见 [05-tech-debt-and-risks.md](05-tech-debt-and-risks.md#r2) 与 [runtime-adapter 设计](../architecture/runtime-adapter.md)。

### 4.6 RPC 不提供的能力 ✔

- **没有"列出会话"命令**。107 种帧里只有按 id / path 切换的 `switch_session` / `open_session`，以及查询占用的 `get_session_lease`。两个参考项目都是直接扫描会话文件来生成列表的。
- 不提供 MCP 认证挑战的 UI 通道。
- 设置文件读写**不在 RPC 内**，而是由 `omp config` CLI 子命令承担（见 §5）。

## 5. 状态与配置（不可破坏的资产）✔

Minds 与终端里的 omp 共用同一份用户状态。这些路径及其格式是 OMP 的地盘：

| 资产            | 位置                                                                              | 官方读写途径                                                                            |
| --------------- | --------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| 会话            | `~/.omp/agent/sessions/<encoded-cwd>/<timestamp>_<sessionId>.jsonl`               | RPC `open_session` / `switch_session` / `get_messages_page`                             |
| 全局设置        | `~/.omp/agent/config.yml`                                                         | `omp config list --scope global --json` / `config set` / `config reset` / `config path` |
| 项目设置        | `<cwd>/.omp/config.yml`                                                           | 同上（项目作用域）                                                                      |
| 自定义 Provider | `~/.omp/agent/models.yml`                                                         | 文件本身；`omp models` 验证发现                                                         |
| MCP 服务器      | 项目 `.omp/mcp.json`；用户 `~/.omp/agent/mcp.json`                                | 文件本身（OMP 只写这两个主路径）                                                        |
| Agent 定义      | 项目 `.omp/agents/*.md`；用户 `~/.omp/agent/agents/*.md`                          | Markdown + frontmatter；`omp agents` 子命令                                             |
| Skills          | 各 provider 根下 `skills/<name>/SKILL.md`；托管技能 `~/.omp/agent/managed-skills` | `omp skills`                                                                            |
| 授权缓存        | `approval-cache.db`（agent 目录下）                                               | 由 OMP 自己维护，`/forget-approvals`                                                    |
| Profile         | `~/.omp/profiles/<name>/agent/`                                                   | `--profile`                                                                             |
| 目录重定位      | 环境变量 `PI_CODING_AGENT_DIR`                                                    | —                                                                                       |

## 6. 分发方式 ✔

| 渠道                  | 说明                                                                                                                                     |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| 官方安装脚本          | `https://omp.sh/install`（Windows：`install.ps1`），从 `https://build.stencil.so` 拉取预编译单文件二进制，**安装前校验 SHA-256**；六平台 |
| npm / Bun             | `bun install -g @oh-my-pi/pi-coding-agent`（需 Bun ≥ 1.4.4）                                                                             |
| Homebrew / Nix / mise | `brew install can1357/tap/omp` 等                                                                                                        |

发版节奏极快：两个参考项目分别在 12-04、12-06 锁定 19.2.1 与 19.4.4，而上游当日已是 19.4.6。

## 7. 官方 Rust 客户端 `omp-rpc` ✔

路径 `sdk/rust/omp-rpc`，对 Tauri 后端而言是最重要的发现：

| 项          | 事实                                                                                                                                                                         |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 版本 / 发布 | `0.1.0`，`publish = false`（**未发布到 crates.io**，只能 vendoring 或 git 依赖）                                                                                             |
| 依赖        | 仅 `serde` + `serde_json`（Unix 下另有 `libc`），无 async runtime                                                                                                            |
| 模型        | **阻塞式**：独立读线程 + 写线程 + channel；`Client::spawn` 启动进程，`from_io` 接管任意管道                                                                                  |
| 协商        | 读到 `ready` 后自动协商 v2，自动完成 `rpc_chunk` 重组与校验                                                                                                                  |
| 能力        | `call`（带超时）、`prompt_and_wait`（按请求 id 等待 `prompt_result`）、`get_messages`（v2 自动分页）、宿主工具、宿主 URI、`send` 写 UI 响应、`close` / drop 时拆除整个进程组 |
| `wire.rs`   | 7753 行，由 schema 生成，含全部帧的 serde 类型与联合类型；未知帧解为 `Unknown(Value)`                                                                                        |
| 测试        | wire 测试 + 基于内存管道的脚本化服务器传输测试；可选对真实 `omp --mode rpc` 的冒烟测试                                                                                       |

规模：`client.rs` 1176 行、`frame.rs` 199、`host_tool.rs` 189、`host_uri.rs` 183、`launch.rs` 107、`turn.rs` 122。

## 8. 结论：Minds 应如何接入 OMP

**推荐排序：**

1. **`omp --mode rpc-ui` + 官方 Rust 客户端**（首选）。进程隔离、语言无关、协议有版本协商与 schema、审批 / 表单 / 对话框往返完整；Minds 后端是 Rust，可直接 vendoring 官方客户端。
2. 进程内 SDK —— 要求宿主是 Bun 进程，与 Tauri 架构不符，不采用。
3. ACP —— 面向编辑器，能力面窄于 RPC，不采用。
4. CLI 单次执行 —— 仅适合无状态任务。

**必须遵守的约束（"不破坏 OMP"的具体含义）：**

- 不修改、不 patch OMP 源码，不维护私有 fork；只走官方 RPC / CLI 接口。
- 不直接改写 `~/.omp` 下的文件格式语义；设置走 `omp config`，Provider / MCP / Agent 文件若需写入必须**保留未知字段**（合并式写入）。
- 会话只经 RPC 读取，不把 JSONL 当作稳定 API 依赖；若必须索引（列表功能），解析要容错并隔离在适配器内。
- 尊重 OMP 的审批 tier 与 fail-closed 语义，绝不替用户放行。
- 与终端 omp 并存时用 `get_session_lease` 避免抢占。
