# Codex CLI 0.174.0 机制考古

> 对象：本机 OpenAI Codex CLI 0.174.0，入口 `C:\Users\Lie\AppData\Local\Programs\OpenAI\Codex\bin\codex.exe`（软链到 `C:\Users\Lie\.codex\packages\standalone\current\bin\codex.exe`）。只读 `~/.codex`，未发送真实模型请求；唯一运行时探针把 `CODEX_HOME` 指向临时目录，仅执行 `initialize` 与 `thread/start`。

## 证据等级

| 标记           | 含义                                                                          |
| -------------- | ----------------------------------------------------------------------------- |
| **【命令】**   | 本机 `--help`、`doctor`、`features`、`debug`、`migrate-rollouts` 输出，可复跑 |
| **【文件】**   | 直接读取 `C:\Users\Lie\.codex` 的配置、JSONL、SQLite（只读）                  |
| **【探针】**   | 临时 `CODEX_HOME` 下启动 `codex app-server` 并发 JSON-RPC                     |
| **【二进制】** | `codex.exe` / `app.asar` 抽取字符串，仅作实现线索                             |
| **【推断】**   | 由证据组合出的判断，未端到端验证；**未核实** = 无直接证据                     |

配置中的 token/key 一律不输出。

## 1. 配置模型

`C:\Users\Lie\.codex\config.toml` 共 210 行，结构为“根级标量 + 命名空间表”，无 `[profiles]`。`codex doctor --json` 显示解析成功，但忽略两个键：`disable_response_storage`、`computer_use.windows.always_allowed_app_ids`。

| 位置       | 键                                                                                                                                                                                                   | 说明                                                                                       |
| ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| `:1-7`     | `model_provider`, `model`, `model_reasoning_effort`, `disable_response_storage`, `notify`, `approvals_reviewer`                                                                                      | 自定义 provider；`notify` 是 turn 结束回调程序；reviewer 为 `user`                         |
| `:8-13`    | `[model_providers.custom]`：`name`, `base_url`, `wire_api`, `requires_openai_auth`, `experimental_bearer_token`                                                                                      | `wire_api="responses"`；token 脱敏                                                         |
| `:15-49`   | `[plugins."<name>@<marketplace>"]` × 12                                                                                                                                                              | 每项仅 `enabled=true`，如 `browser-use@openai-bundled`、`pdf@openai-primary-runtime`       |
| `:51-62`   | `[desktop]`：`appearanceTheme`, `localeOverride`, `enabled-reasoning-efforts`, `migratedFollowUpQueueToSteer`, `toys-confetti-enabled`；`[desktop.open-in-target-preferences]` 的 `global`/`perPath` | 桌面 UI 偏好混放                                                                           |
| `:64-65`   | `[windows] sandbox = "unelevated"`                                                                                                                                                                   | Windows 沙箱实现选择                                                                       |
| `:67-164`  | `[mcp_servers.*]` × 12                                                                                                                                                                               | `command`/`args`/`env`/`env_vars`/`startup_timeout_sec`/`tool_timeout_sec`；本机全为 stdio |
| `:166-173` | `[projects.'<path>'] trust_level` × 3                                                                                                                                                                | 均为 `trusted`                                                                             |
| `:175-181` | `[marketplaces.<name>]`：`source_type`, `source`                                                                                                                                                     | 两个本地 marketplace                                                                       |
| `:183-187` | `[tui]`、`[tui.model_availability_nux]`                                                                                                                                                              | TUI 状态                                                                                   |
| `:189-195` | `[hooks.state.'<file>:<event>:<idx>'] trusted_hash` × 2                                                                                                                                              | Hook 信任哈希                                                                              |
| `:197-198` | `[notice.model_migrations]`                                                                                                                                                                          | 模型名迁移提示                                                                             |
| `:200-206` | `[model_providers.magpie]`：`name`, `base_url`, `wire_api`, `experimental_bearer_token`, `http_headers`                                                                                              | 本地 3425 端口备用 provider                                                                |
| `:208-210` | `[computer_use.windows.always_allowed_app_ids]`                                                                                                                                                      | 当前版本忽略                                                                               |

MCP server 名称：`node_repl`、`matlab`、`godot-runtime`、`godot-coding-solo`、`godot-fullcontrol`、`godot-ai`、`gitnexus`、`rea`、`cnki`、`zotero`、`openalex`、`edaforge`。插件：`browser-use`、`documents`、`pdf`、`spreadsheets`、`presentations`、`template-creator`、`visualize`、`codex-app-tools`、`browser`、`unified-computer-use`、`chrome`、`computer-use`。

Profile 已换代：`-p/--profile` 说明为“Layer `$CODEX_HOME/<name>.config.toml` on top of base user config”；二进制明确 `profile` 与 `[profiles]` 为 legacy，不能再写。`--strict-config` 可拒绝未识别字段。

这套配置实际是三层：用户 `config.toml` 给默认值，`<name>.config.toml` 做场景覆盖，`%ProgramData%\OpenAI\Codex\requirements.toml` 做机器级强制（二进制提示旧 `managed_config.toml` 已不支持）。对本机的启示是：不要把“用户偏好”“项目信任”“机器强制”混成一个可随意改写的 JSON；至少要在数据模型上分开，否则企业策略会被用户配置覆盖。

## 2. 会话模型

`sessions/` 按日期分层：`sessions\2026\12\06\rollout-2026-12-06T22-39-48-<uuid>.jsonl`。本机 146 个文件（119 个 `.jsonl.zst`、27 个明文 `.jsonl`，约 714 MB）。`archived_sessions/` 是扁平目录，26 个 `.jsonl.zst`，约 20 MB；`state_5.sqlite.threads` 的 `rollout_path` 已指向归档目录，并带 `archived`/`archived_at`。二进制注释：“`archived_sessions` are archived and rows under `sessions` are active”【二进制】。

**格式是 append-only JSONL**，每行 `{timestamp, ordinal, type, payload}`。观察到的 `type`：

| 类型                 | 作用                                                                                                                                      |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `session_meta`       | 会话头：id、cwd、originator、CLI 版本、provider、基座指令、`history_mode`、git                                                            |
| `turn_context`       | 每回合边界与执行环境快照（见 §3）                                                                                                         |
| `response_item`      | 模型可见内容；子类型 `message`、`reasoning`、`custom_tool_call(_output)`、`function_call(_output)`、`additional_tools`、`web_search_call` |
| `event_msg`          | 轻量状态：`task_started`、`task_complete`、`item_completed`、`thread_settings_applied`、`token_count`                                     |
| `token_usage_record` | 回合/线程 token 用量（含 cached、reasoning）                                                                                              |
| `world_state`        | 运行时世界状态快照                                                                                                                        |

二进制 `RolloutItemWire` 还有 `compacted`、`retained_context`、`security_risk_score` 等变体【二进制】。`session_meta` 当前字段含 `account_scoped`、`session_id`、`id`、`runtime_workspace_roots`、`originator`（如 `Codex Desktop`）、`source`（如 `vscode`）、`thread_source`、`model_provider`、`history_mode:"paginated"`、`context_window.window_id`、`git.{commit_hash,branch}`；2026-05 旧样本只有 `session_id/id/timestamp/cwd/originator/cli_version/source/model_provider/base_instructions`，没有 `runtime_workspace_roots`、`thread_source`、`history_mode`、`context_window`、`git`，格式在演进【文件】。

**id 与命名**：schema 注明 thread id 为 UUIDv7；`thread/name/set` 设 `name`，`threads` 表另有 `title`（首条消息）与 `name`（用户命名）。`session_index.jsonl`（84 行）是 `{"id","thread_name","updated_at"}` 轻量索引。CLI 的 `archive`/`delete`/`unarchive` 均接受“UUID 或 session name，UUID 优先”。

**fork/resume/queue**：`fork [ID] [PROMPT]` 支持 `--last`/`--all`，`exec fork` 为非交互版；`thread/fork` 更细，支持 `beforeTurnId`、`lastTurnId`、`excludeTurns`、`attachToSource`，返回 `forkedFromId`。分叉文件名出现 `<源uuid>_<新uuid>` 后缀（本机样本）。`resume --last` 直接续最近会话，默认按 cwd 过滤，`--all` 关闭；`--include-non-interactive` 纳入 `exec` 会话。`queue --thread <UUID|name> --message <TEXT> [--resume]` 写 `queue_1.sqlite.queued_items(id, thread_id, payload_json, queue_order, …)`；`payload_json` 是 `UserInput`（文本/图片），队列消息用线程自己的模型。

值得注意的是 `history_mode` 有 `legacy` 与 `paginated` 两代。本机新会话全部是 `paginated`，历史正文改存 `thread_history_1.sqlite` 的 `thread_turns`/`thread_items`（`rollout_ordinal`、`rollout_byte_offset` 做定位），rollout 文件仍保留但不再是唯一读取路径；`migrate-rollouts` 扫描本机 172 个 rollout，报告“0 eligible / 172 already paginated”。这意味着外部程序读会话时应优先用 `thread/turns/list` 与 `thread/items/list`，把 JSONL 当审计副本而不是主存储。

`archive` 与 `delete` 是两种语义：archive 只移动文件并置 `archived=1`/`archived_at`，可 `unarchive` 恢复；delete 是永久删除，`--force` 要求参数必须是 UUID（不能用名称），避免误删。`thread/revert` 则是第三种：它不改线程元数据，而是用 `beforeTurnId` 生成“替换历史”，把该 turn 及之后全部排除——这为 GUI 的“回到某条消息重来”提供了官方原语，比复制新会话更贴近用户心智。`thread/compact/start` 与 `thread/inject_items` 同样是协议级能力：前者显式压缩上下文，后者允许宿主注入条目而不伪造用户消息。

## 3. TurnContext

文档所称 `TurnContextItem` 在 `codex.exe` 中检索不到字面量（0 次），落盘类型是 `turn_context`，对应 `RolloutItemWire::TurnContext`。字段以实际 JSONL 为准（Rust 类型名**未核实**）。最新会话 `sessions\2026\12\06\rollout-2026-12-06T22-39-48-...jsonl:13`：

| 字段                                                                         | 示例/含义                                                         |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| `turn_id`, `root_turn_id`                                                    | 本回合/根回合 UUIDv7                                              |
| `cwd`                                                                        | `D:\Users\Lie\Desktop\毕业论文`                                   |
| `approval_policy`, `approvals_reviewer`                                      | `never` / `user`                                                  |
| `sandbox_policy`                                                             | `{"type":"danger-full-access"}`                                   |
| `permission_profile` / `active_permission_profile`                           | `{"type":"disabled"}` / `{"id":":danger-full-access"}`            |
| `model`, `effort`, `summary`                                                 | `gpt-6.2-sol` / `max` / `none`                                    |
| `collaboration_mode`                                                         | 旧样本含 settings.model、reasoning_effort、developer_instructions |
| `disabled_plugin_ids`, `comp_hash`, `multi_agent_version`, `realtime_active` | 插件禁用、压缩哈希、多代理版本、实时标志                          |

跨 24 个会话统计：`turn_id`、`root_turn_id`、`disabled_plugin_ids`、`cwd`、`approval_policy`、`approvals_reviewer`、`permission_profile`、`active_permission_profile`、`model`、`comp_hash`、`multi_agent_version`、`realtime_active`、`effort`、`summary`、`sandbox_policy` 这 15 个字段出现率 100%，`file_system_sandbox_policy` 出现于 21 个会话，`collaboration_mode` 13 个。可见 TurnContext 是每回合重写的完整快照，不是增量。`codex debug` 只有 `models`/`prompt-input`/`app-server`，无 rollout 字段导出命令。

从消费方角度，TurnContext 有三个用途：一是**审计**——回答“这一回合到底在哪个目录、用什么模型、什么权限跑的”；二是**重放**——把同一 turn 的 `turn_context` 与后续 `response_item` 配对，可在不调用模型的情况下重建输入；三是**差异检测**——比较相邻 turn 的 `model`/`effort`/`sandbox_policy`，能看出用户中途切模型或放开权限。注意压缩后旧 turn 的上下文不会保留全部原文，`compacted` 记录与 `history_mode=paginated` 的 `thread_turns.rollout_byte_offset` 是找回边界的线索。若 Minds 要做“回合级时间线”，建议直接存 `turn_id` + 上述字段的规范化副本，而不是长期依赖 Codex 的私有 rollout 格式。

## 4. App Server 协议（重点）

`codex app-server` 是正式程序化入口（experimental），协议资产完整：

| 能力     | 证据                                                                                                                                                                                                                |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 传输     | `--listen stdio://`（默认）、`unix://`、`unix://PATH`、`ws://IP:PORT`、`off`；`--stdio` 等价 stdio【命令】                                                                                                          |
| 子命令   | `daemon`（bootstrap/start/restart/update/enable-remote-control/disable-remote-control/stop/version）、`proxy --sock`、`generate-ts --out`、`generate-json-schema --out`【命令】                                     |
| WS 鉴权  | `--ws-auth capability-token` 或 `signed-bearer-token`；配 `--ws-token-file`、`--ws-token-sha256`、`--ws-shared-secret-file`、issuer/audience【命令】                                                                |
| 协议生成 | **带 `--experimental`**：43 个顶层 schema、442 个 `v2/`、2 个 `v1/`，`generate-ts --experimental` 产出 981 个 `.ts`；**不带该标志**：37 / 293 / 2，`generate-ts` 产出 806 个 `.ts`【探针，2026-12-07 复跑两次一致】 |

**帧格式是一行一个 JSON-RPC 对象**。探针向 stdio 写入 `{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"probe","version":"0.0.0"}}}`，`readline` 收到单行响应：`{"id":1,"result":{"userAgent":"probe/0.174.0 ...","codexHome":"...","platformFamily":"windows","platformOs":"windows"}}`。再发 `thread/start`（`ephemeral:true`、`sandbox:"danger-full-access"`、`approvalPolicy:"never"`），收到完整 `Thread`（id、`historyMode:"paginated"`、`status:{"type":"idle"}`、cwd、model、`turns:[]`）。**注意响应里没有 `"jsonrpc":"2.0"` 字段，导出的 envelope schema 也不要求它**；客户端应按“有 id + result/error 即响应、有 method 无 id 即通知”判断，不要强制校验版本字段。`app.asar` 中另有 vscode-jsonrpc 风格的 `ReadableStreamMessageReader`（`Content-Length` 分帧），与 CLI app-server 的 stdio JSONL 不是同一条通道【二进制+推断】。

Envelope：`JSONRPCRequest{id,method,params,trace?}`、`JSONRPCNotification{method,params}`、`JSONRPCResponse{id,result}`、`JSONRPCError{id,error}`。`initialize` 支持 `clientInfo` 与 `capabilities`（`experimentalApi`、`extensions`、`optOutNotificationMethods`、`requestAttestation`、`requiredHumanApproval`）。

协议面：schema 提取到 **189 个 ClientRequest 方法、82 个 ServerNotification、10 个 ServerRequest**（均含实验性方法；不带 `--experimental` 时为 110 / 87 / 10 —— 通知反而少 5 个，因为部分通知带实验性字段而被排除）。核心族：线程 `thread/start|resume|fork|list|read|archive|delete|unarchive`、`thread/turns/list`、`thread/items/list|read`、`thread/revert`、`thread/compact/start`、`thread/search`；回合 `turn/start|steer|interrupt`；队列 `thread/queue/*`；配置/模型 `config/read|value/write|batchWrite`、`model/list`、`permissionProfile/list`；工具 `mcpServerStatus/list`、`mcpServer/tool/call`、`skills/list`、`plugin/*`、`fs/*`、`process/*`；审批 ServerRequest `item/commandExecution/requestApproval`、`item/fileChange/requestApproval`、`item/permissions/requestApproval`、`item/tool/requestUserInput`、`mcpServer/elicitation/request`；通知 `turn/started|completed`、`item/started|completed`、`item/agentMessage/delta`、`item/commandExecution/outputDelta`、`thread/tokenUsage/updated`。

**与 `codex exec --json` 的差别**：`exec --json` 是单向 JSONL 事件流，适合“提交一次、读结果”；不能在同一进程内回答审批、steer、打断、排队、列线程或分页读历史。app-server 是双向 RPC，可反向发审批/提问请求。`exec` 的 `--remote` 只是挂到已有 app-server 执行一次，不是完整控制面。

**Minds 能否直接驱动**：可以。最稳是把 `codex app-server --listen stdio://` 作为子进程，按行写读；或用 daemon + `app-server-control\app-server-control.sock`/WebSocket。协议虽 experimental，但能生成 TS 与 JSON Schema，适合类型化客户端。注意 `doctor` 当前报“background server socket is stale or unreachable”，MVP 应优先自带 stdio 子进程。

`remote-control` 是另一层：`start`/`stop`/`pair`，内部是“带 remote control 的 app-server daemon”，配 `--json` 输出；配对码是短期凭证。它面向“从另一台设备接管本机 Codex”，不是给同机 GUI 的首选。`--remote ws://…` 与 `--ws-auth` 则允许 TUI 连远端 app-server，说明协议既可本地 stdio，也可网络 WebSocket。

协议还有一个对 GUI 很关键的设计：`ServerRequest` 的审批请求是**结构化清单**。`CommandExecutionRequestApprovalParams` 含 `command`、`cwd`、`commandActions`、`additionalPermissions`、`networkApprovalContext`、`proposedExecpolicyAmendment`、`availableDecisions`；`FileChangeRequestApprovalParams` 含 `grantRoot`。UI 可据此渲染“本次将写入 3 个文件 / 访问某主机”，而不是解析自然语言。`TurnStartParams` 还支持 `additionalContext`（`untrusted`/`application` 两类来源）、`outputSchema`、`responsesapiClientMetadata`，可作为 Minds 注入外部上下文与结构化输出的官方入口。

## 5. 沙箱与审批

CLI 沙箱三档：`read-only`、`workspace-write`、`danger-full-access`。审批 CLI 暴露 `on-request`、`never`；schema 还保留 `untrusted` 与 granular（`sandbox_approval`、`rules`、`skill_approval`、`request_permissions`、`mcp_elicitations`）。另有 `--approve-for-me`（自动 review，workspace-write）与 `--dangerously-bypass-approvals-and-sandbox`。

`codex sandbox` 参数：`-P/--permission-profile`（内置 `:read-only`、`:workspace`、`:danger-full-access`）、`-p/--profile`、`--sandbox-state-json`、`--sandbox-state-readable-root`、`--sandbox-state-disable-network`、`uninstall`（清理 legacy Windows sandbox 账户与网络规则）。平台实现：帮助写“Windows restricted token sandbox”；二进制含 `seatbelt sandbox is only available on macOS`、`landlock`/`bubblewrap`（Linux）、`windows_sandbox`/`WFP`（Windows）及“unelevated restricted-token sandbox cannot enforce deny-read restrictions... refusing to run unsandboxed”。Windows 的 `unelevated` 是受限令牌 + WFP，不是 macOS seatbelt，某些 deny-read 语义直接拒绝而非降级。

运行时验证（临时目录）：`codex sandbox -P :read-only -C <tmp> -- powershell -Command "Set-Content out3.txt"` 返回 `UnauthorizedAccessException`；`-P :workspace` 成功写出 `out4.txt`【探针】。

平台矩阵（帮助文本 + 二进制字符串）：

| 平台    | 实现                                                                                 | 证据                                                                                                                                                                        |
| ------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS   | seatbelt                                                                             | `seatbelt sandbox is only available on macOS`；二进制含 `seatbelt` 分支                                                                                                     |
| Linux   | Landlock + bubblewrap + seccomp                                                      | 字符串含 `landlock`、`bubblewrap`、`use_legacy_landlock`、`seccomp`                                                                                                         |
| Windows | restricted token + WFP 网络过滤；`unelevated` 为默认，另有 `windows_sandbox_service` | `codex sandbox --help` 写“Windows restricted token sandbox”；字符串含 `WFP`、`windows_sandbox`、`unelevated restricted-token sandbox cannot enforce deny-read restrictions` |

`codex sandbox uninstall` 专门清理“legacy Windows sandbox 的机器级账户与网络规则”，说明旧实现曾创建本地账户；现版本改为受限令牌后仍需清理残留。Minds 若复用这套沙箱，应把“安装/卸载机器级副作用”当成显式生命周期，而不是一次性调用。

审批持久化：`CommandExecutionApprovalDecision` 枚举为 `accept`、`acceptForSession`、`acceptWithExecpolicyAmendment`、`applyNetworkPolicyAmendment`、`decline`、`cancel`。`acceptForSession` 写会话级缓存；`acceptWithExecpolicyAmendment` 写 execpolicy（本机 `rules\default.rules` 有 87 条 `prefix_rule(..., decision="allow")`）；`applyNetworkPolicyAmendment` 写主机级 allow/deny。Hook 信任另存为 `config.toml:189-195` 的 `trusted_hash`。线程当前 `sandbox_policy`/`approval_mode` 也落在 `state_5.sqlite.threads`。

## 6. AGENTS.md 与项目输入

查找链：`AGENTS.override.md` → `AGENTS.md` → `project_doc_fallback_filenames`（默认 `[]`），受 `project_doc_max_bytes=32768` 限制；项目根由 `project_root_markers=[".git"]` 判定【二进制默认值 + config 未覆盖】。作用域为所在目录树，越深越优先；CWD 到 repo root 的文件随 developer 消息注入。

本机验证：`~/.codex/AGENTS.md` 为 0 字节。在 `D:\Users\Lie\Desktop\毕业论文` 执行 `codex debug prompt-input "test"`，末条 user 消息为 `# AGENTS.md instructions for D:\Users\Lie\Desktop\毕业论文`，正文约 1.1 万字符（UTF-8 下约 20+ KB，未触及 32 KB 预算）【探针】。

`.agents/` 受支持，作为**项目级 skill 根**：同一份 prompt-input 的 `<skills_instructions>` 列出 `r6 = D:/Users/Lie/Desktop/毕业论文/.agents/skills` 及其中 `ws63-mesh-lab`。用户级根还有 `~/.codex/skills`、`~/.agents/skills`、`~/.codex/skills/.system`、插件缓存。自定义 `~/.codex/prompts/`：本机不存在，二进制未见明确加载逻辑，**未核实**。

项目信任：`[projects.'<path>'].trust_level="trusted"`（本机 3 条）。`exec --trust` 说明为“保存项目及未来会话信任，包括沙箱外 MCP 命令；即使 `--ephemeral` 也持久化；不覆盖显式 untrusted”。`state_5.sqlite` 的 `projects`/`project_roots` 是桌面端项目分组，与 TOML 信任表是两套数据。`~/.codex/hooks.json` 定义 `PreToolUse`/`PostToolUse` matcher 与命令。

`AGENTS.md` 的预算与优先级是硬约束：`project_doc_max_bytes=32768` 只限制项目文件，全局与线程指令另算；超出时二进制提示“Trim your project instructions... or increase project_doc_max_bytes”。同目录 `AGENTS.override.md` 优先于 `AGENTS.md`，`project_doc_fallback_filenames` 可追加 `CLAUDE.md` 之类别名（默认空）。本机没有全局 `~/.codex/AGENTS.md` 内容，只有项目级注入；`D:\Users\Lie\Desktop\毕业论文\AGENTS.md` 实测 20311 字节，低于 32 KB 预算，所以能整段进入上下文。

## 7. 插件与 MCP

`codex plugin`：`add`、`list`、`remove`、`marketplace add|list|upgrade|remove`。插件以“名称@marketplace”标识，配置仅 `[plugins."<id>"] enabled=true`；marketplace 用 `source_type`/`source` 声明（本机 local，也支持 Git）。插件目录示例 `plugins\cache\openai-bundled\browser\26.1201.41126\`，含 `.codex-plugin\plugin.json`、`skills\`、`scripts\`、`docs\`。`plugin.json` 字段：`name`、`version`、`description`、`author`、`homepage`、`repository`、`license`、`keywords`、`skills:"./skills/"`、`hooks`（按 `Interrupt`/`SubagentStop`/`Stop` 配 `mcp_tool`）、`interface`（displayName、capabilities、图标、默认 prompt）。插件 = skills + hooks + MCP/app 能力的打包单位。

MCP 配置 `[mcp_servers.<name>]`，本机 12 个全为 stdio（`command`+`args`+`env`/`env_vars`+超时）。CLI 支持 streamable HTTP：`mcp add <NAME> --url <URL>`，可带 `--bearer-token-env-var`、OAuth 参数；stdio 用 `mcp add <NAME> -- <COMMAND...>`。`mcp list --json` 返回 `transport.type`（stdio/HTTP）、`enabled`、`disabled_reason`、`startup_timeout_sec`、`tool_timeout_sec`、`auth_status`。配置层还支持 `http_headers`、`env_http_headers`、`enabled_tools`/`disabled_tools`、`default_tools_approval_mode`【二进制键名】。

加载顺序上，插件与 MCP 是两套命名空间但会互相引用：插件 manifest 可以声明 hooks 并调用某个 MCP server 的工具（本机 browser 插件的 `Stop` hook 调 `node_repl.turn_ended`），而 `mcp list` 里也会出现 `codex_app`、`cua_repl` 这类由插件注入的 server。`plugin list --json` 的每项带 `pluginId`、`marketplaceName`、`version`、`source.{source,path}`、`installPolicy`、`authPolicy`，可作为 Minds 插件注册表的字段参考；注意 `installPolicy` 与 `authPolicy` 是分开的两个枚举，说明“装不装”和“用不用登录”不是同一决策。

`codex plugin marketplace` 支持 local 与 Git 源，`upgrade` 只刷新 Git 快照；本机两个 marketplace 都是本地路径，指向 `.cache\codex-runtimes` 与 `.codex\.tmp\bundled-marketplaces`。这意味着“bundled 插件”并不是编译进二进制，而是安装期解包到用户目录，版本号随桌面端发布走（如 `26.1201.41126`）。Minds 若做插件市场，可借鉴“marketplace 快照 + 安装缓存 + 版本目录”的三层结构，便于回滚与离线。

## 8. apply_patch 与编辑格式

先区分两件事：

- `codex apply <TASK_ID>`：把 agent 产出的最新 diff 以 `git apply` 应用到工作树，用于任务/云端产物落地，不是回合内编辑工具；`codex cloud apply` 同理。
- 回合内 `apply_patch`：模型直接调用的编辑工具。

本机 `codex debug models --bundled` 显示 14 个模型全部 `apply_patch_tool_type:"freeform"`。`debug prompt-input` 的 developer 消息写明：“The `apply_patch` tool can be used to edit files. This is a FREEFORM tool, so do not wrap the patch in JSON.”，TS 声明为 `apply_patch(input: string)`，语法是 `*** Begin Patch`/`*** Update File`/`@@`/`*** End Patch`。没有找到结构化开关：`features list` 中 `apply_patch_freeform`、`apply_patch_preserve_line_endings` 均为 `removed`，`apply_patch_streaming_events` 为 under development。最近 24 个会话 3978 次 `custom_tool_call name=exec`、0 次顶层 `apply_patch`，说明当前走 `unified_exec`/code_mode，`apply_patch` 是 `exec` 脚本内的嵌套工具【文件+推断】。Minds 做补丁预览时必须解析自由格式文本。

## 9. 对 Minds 的启示

1. **新增 `crates/runtime-codex`，直接说 app-server 的 JSONL**。wire 类型只出现在该 crate 或 `crates/vendor/codex-protocol/`，符合 `AGENTS.md` 的“UI 与 packages 对 runtime 零感知”。流程：`initialize` → `thread/start` → 把 `item/*`、`turn/*` 通知映射到 `RuntimeEvent`，把 ServerRequest 映射到 `UiRequested`。
2. **不要只用 `codex exec --json`**。它缺审批、steer、打断、队列；Minds 的“可干预运行”必须走 app-server，`exec --json` 仅作无 UI 批处理后备。
3. **会话按 thread 建模，不碰私有文件**。用 `thread/list`、`thread/turns/list`、`thread/items/list` 分页读取；`thread/archive|unarchive|delete` 管生命周期；UUIDv7 与用户命名分开存。桌面端 asar 也明确要求“Never inspect raw rollout files, SQLite databases...”，Minds 应遵守同一契约。
4. **TurnContext 作为运行检查器模型**。每回合记录 `cwd`、`model`、`effort`、`approvalPolicy`、`sandbox`、`permissionProfile`、`collaborationMode`，形成自有 turn 元数据表；比事后解析 Codex 的 `turn_context` 稳，也便于跨 harness 统一。
5. **权限做成显式状态机**。三档 sandbox + granular approval + `acceptForSession`/execpolicy/network 三类持久化分开建模；UI 明确“只本次/本会话/写规则”。Windows 要提示 `unelevated` 的 deny-read 限制，避免误以为等同 seatbelt。
6. **项目输入沿用 `AGENTS.override.md` → `AGENTS.md` → fallback 的优先级，并把 `.agents/skills` 定为项目级 skill 根**。在 `docs/architecture/runtime-adapter.md` 的 `RuntimeDescriptor.capabilities` 中暴露“是否支持项目 skill / AGENTS 链”。

## 10. 证据边界

| 项                                         | 状态                                                                                           |
| ------------------------------------------ | ---------------------------------------------------------------------------------------------- |
| `TurnContextItem` 这个 Rust 类型名         | **未核实**；二进制无字面量，只有 `RolloutItemWire::TurnContext`，落盘 `type` 为 `turn_context` |
| `~/.codex/prompts/` 自定义 slash prompt    | **未核实**；本机目录不存在，二进制未见明确加载逻辑                                             |
| `remote-control pair` 的完整握手与凭证格式 | 仅 `--help`，未实际配对；`remote-control` 在 `features list` 中为 `removed`，但命令仍可用      |
| HTTP/streamable MCP                        | 协议与 `mcp add --url` 支持，本机无实例，未做端到端验证                                        |
| `apply_patch` 的结构化变体                 | 当前 14 个模型全为 `freeform`；`apply_patch_freeform` feature 已 removed，无结构化开关         |
| Windows 沙箱的完整隔离强度                 | 只验证了 `:read-only` 拒绝写、`:workspace` 允许写；WFP 规则与账户细节来自字符串，未逐项验证    |

会话另外两个入口可作旁证：`codex agents` 是 TUI 的“agent command center”，用于浏览/切换会话；`session_index.jsonl` 则是给快速列表用的轻量索引。两者都不改变“thread 是唯一会话实体”的结论。

## 11. 复跑清单

```bash
codex --version
codex --help
codex app-server --help
codex app-server generate-json-schema --out <tmp> --experimental
codex app-server generate-ts --out <tmp> --experimental
codex debug models --bundled
codex debug prompt-input "hi"
codex features list
codex mcp list --json
codex plugin list --json
codex doctor --json
codex migrate-rollouts
codex sandbox -P :read-only -C <tmp> -- powershell -Command "Set-Content out.txt"
```

会话样本：`C:\Users\Lie\.codex\sessions\2026\12\06\rollout-2026-12-06T22-39-48-01a24bcb-244f-7050-8860-c83e5e0c97fe_01a24bcb-fa93-7410-9215-933e64fb221e.jsonl`（`session_meta` 第 1 行、`turn_context` 第 13 行、`token_usage_record` 第 22 行）。旧格式样本：`sessions\2026\05\03\rollout-2026-05-03T17-42-56-019ded38-33a0-7791-87d6-5cb3b7e6c260.jsonl.zst`（需 `zstd -d`）。SQLite 只读打开：`state_5.sqlite`（threads/projects）、`queue_1.sqlite`（queued_items）、`thread_history_1.sqlite`（thread_turns/thread_items）。
