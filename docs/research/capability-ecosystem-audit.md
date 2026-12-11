# 能力生态审计：现有仓库能为“能力中心”提供什么

- 日期：2026-12-11
- 范围：MCP / Skill / 工具发现 / 提示词与上下文注入 / 权限审批 / 设置与首启向导 / 第三方安装 / 密钥 / 日志 / Windows 进程 / 与 repo-map 的重叠
- 方法：逐个阅读下文列出的源文件与 ADR；凡标“已核实”的结论都来自本次阅读，未读到的写明【待核实】。
- 关联：ADR-0017、ADR-0018、ADR-0019、ADR-0023、ADR-0024、ADR-0029、ADR-0030；外部生态见 [capability-ecosystem-landscape.md](capability-ecosystem-landscape.md)。

## 0. 结论速览

| 领域             | 现状成熟度 | 建议               |
| ---------------- | ---------- | ------------------ |
| MCP 配置管理     | 高         | 扩展               |
| Skill 管理       | 中         | 扩展               |
| OMP Runtime 适配 | 高         | 保持，补能力探测   |
| 工具发现（MTS）  | 低         | 重做发现路径       |
| 系统提示词注入   | 中         | 扩展               |
| 上下文注入       | 中         | 保持               |
| 权限与审批       | 高         | 扩展到能力粒度     |
| 设置页           | 中         | 新增“能力中心”分组 |
| 首启向导         | 中         | 扩展一个可跳过步骤 |
| 第三方安装       | 低         | 新建安装器         |
| 密钥存储         | 低         | 新建               |
| 日志与诊断       | 高         | 扩展               |
| Windows 进程管理 | 中         | 补进程树回收       |
| repo-map 重叠    | —          | 不引入同类能力     |

一句话：**配置、注入、权限三条主干已经存在且守规矩；缺的是“安装 → 验证 → 托管密钥 → 回收进程”这条生命周期链路。** 能力中心应扩展现有模块，不另起一套。

## 1. MCP 管理

### 现状（已核实）

- `crates/runtime-omp/src/mcp.rs`（681 行）：只读写用户级 `~/.omp/agent/mcp.json`，不碰项目级 `<cwd>/.omp/mcp.json`。
  - 读：缺文件视为空；**解析失败报错而不是当空**，避免覆盖用户文件。
  - 写：临时文件 + rename 原子写；只改 `mcpServers`、`enabledServers`、`disabledServers` 三个键，其余字段原样保留。
  - `upsert_at` 按 patch 合并，不整条替换；切换 transport 时清掉旧 transport 专属字段；stdio 写回时去掉 `type`（OMP 规范形态）。
  - `set_enabled_at` 走 OMP 已读取的 allow/deny 列表，deny 优先；名称校验对齐 OMP schema `^[a-zA-Z0-9_.-]{1,100}$`。
- `apps/desktop/src-tauri/src/commands/mcp.rs`（185 行）：薄层，四个命令 `mcp_snapshot` / `mcp_upsert_server` / `mcp_remove_server` / `mcp_set_enabled`；空的可选字段不进 patch，编辑时不会误清 args/env/headers。
- UI：`apps/desktop/src/features/settings/ui/mcp-section.tsx` + `model/mcp-form.ts`。

### 能力生态视角的缺口

1. **只有配置，没有连接状态。** 快照只告诉“写了什么”，不告诉“连得上吗、暴露了哪些工具”。能力中心的 `ToolsAvailable` / `RuntimeLoadable` 检查需要真实握手。
2. **headers / env 明文落盘。** `Authorization: Bearer …` 直接写进 `mcp.json`（见 §11）。
3. **不支持 OAuth 型远程 MCP**（Context7、GitHub 远程端点）的授权流程；目前只能手填 header。
4. **没有“来源”字段。** 无法区分“用户手动加的”和“能力中心装的”，卸载能力时无法安全地只删自己那条。

### 建议：扩展

- 保持 `mcp.rs` 作为唯一写入点；能力中心通过它写配置，不另写 JSON。
- 来源标记放在 MINDS 自己的 `capabilities.json`（记录 server 名 ↔ capability id），**不往 `mcp.json` 加私有字段**（规则 4）。
- 连接探测复用 `commands/capability.rs` 里已有的 streamable-HTTP 最小客户端，下沉到 crate（见 §5）。

## 2. Skill 管理

### 现状（已核实）

- `crates/runtime-omp/src/skills.rs`（290 行）：发现完全交给 `omp skill list --json <cwd>`，不自己扫描 `~/.agents/skills`；未知字段忽略、无名条目丢弃；warnings 只取 `message`。
- 禁用走 `omp config set skills.ignoredSkills <json数组>`，不直接写 `config.yml`；读忽略列表只做一次本地文件读取。
- `commands/skills.rs`（81 行）：按工作区目录解析，无工作区时回退到 home；错误码 `no-runtime` / `rejected` / `malformed`。
- UI：`features/settings/ui/skills-section.tsx`。

### 缺口

1. **没有安装能力。** 只能列出和开关，不能从 skills.sh / GitHub 仓库装入。
2. 没有内容审查：Skill 是会被模型执行的说明文本，可能附带脚本；目前无预览、无来源校验。
3. 不知道 OMP 实际从哪些目录加载（`baseDir` 有，但“写到哪里 OMP 会读”未建模）【待核实：OMP 的 skill 搜索路径与优先级】。

### 建议：扩展

- 安装优先委托上游官方 CLI（如 `npx skills add <owner/repo>`，见调研文档），MINDS 只负责预览、确认、调用、再用 `omp skill list` 复核。
- 若必须自己落盘，只写入 OMP 已识别的用户级目录，且先展示 `SKILL.md` 全文与附带文件清单。

## 3. OMP Runtime 适配

### 现状（已核实）

- `crates/runtime-omp/src/`：`agents`、`approval`、`config_file`、`providers`、`settings`、`skills`、`mcp`、`startup`、`security`、`ui`、`translate` 等；对 OMP 的所有调用都是 `omp` 子命令或 `--mode rpc-ui`。
- 子进程统一 `minds_runtime::console::hide_window` 并设 `CI=1`。
- 版本锁：`runtime.lock` 编译期内嵌（`pinned_runtime_version`）。

### 缺口

- 没有“当前会话实际加载了哪些 MCP / Skill / 工具”的查询；能力的 `RuntimeLoadable` 检查只能靠 `omp skill list` 或自建握手间接判断【待核实：OMP RPC 是否提供已加载工具列表帧】。

### 建议：保持，补一个能力探测接口

在 `runtime-omp` 内新增只读探测函数，返回 MINDS 自有类型；UI 不感知 OMP（规则 3）。

## 4. 工具发现（MTS）

### 现状（已核实）

- `crates/tool-system/src/mcp.rs`：`McpClient` trait、`MockMcpClient`、`StdioMcpClient::spawn`、`McpExecutor::discover_tools`，把 MCP 工具包装成 `ToolManifest`。
- `commands/tools.rs::discover_mcp_tools`：遍历 MCP 快照，**只处理 stdio**；`StdioMcpClient::spawn(name, command, &[])` **不传 args、不传 env**；任何失败 `continue` 静默跳过；发现的工具注册进 `ToolGateway` 的 registry。

### 缺口

1. 参数与环境被丢弃，`npx -y @playwright/mcp` 这类命令必然失败且无提示。
2. http / sse 服务器完全不参与发现。
3. 失败静默，用户看不到原因。
4. 这条路径是 MINDS 自己再起一份 MCP 进程，与 OMP 运行时加载的那一份重复【待核实：是否会与 OMP 抢占同一资源，如浏览器 profile】。

### 建议：重做发现路径（在原模块内）

- 发现只用于“验证 + 展示工具清单”，用完即关，不常驻。
- 补齐 args/env/headers 与 streamable-HTTP；失败原因写入能力的 `Failed { check, reason }`。

## 5. 系统提示词注入

### 现状（已核实）

- `apps/desktop/src-tauri/src/policy_inject.rs`（94 行，ADR-0019）：L1–L3 稳定前缀经 `--append-system-prompt` 在启动时注入；L4 任务契约前置到提交的提示词；`MINDS_POLICIES_DIR` 可覆盖策略目录。
- `capability_inject.rs`（55 行，ADR-0030）：注册表在 `<app_data>/capabilities.json`；Layer 1 `policy_layer()` 进启动前缀，无 Ready 能力时为空串；Layer 2 `with_hints()` 按触发词前置宿主块。
- `crates/capability/`：`Kind`（mcp/skill/cli/app）、四项 `Check`、`Status`（Installed / Verifying / Ready / Failed / Disabled）、`Policy`、`Registry`、`compose_policy_layer`、`task_hints`；`catalog.rs` 内置 ego(lite)、AnySearch、Context7 三份策略。
- `commands/capability.rs`（**工作区未提交**）：`capability_list` / `install` / `set_enabled` / `verify`；目前只实现 AnySearch 安装（写 http MCP 条目）与一个最小 streamable-HTTP MCP 客户端（含 `Mcp-Session-Id`、SSE 解析、429 识别）。

### 缺口

1. `capability_inject::save` 是直接 `fs::write`，**不是原子写**，与 `mcp.rs` 的标准不一致。
2. `load()` 解析失败静默返回空注册表，下一次 `save` 会覆盖用户数据——与 `mcp.rs` 的“解析失败报错”原则相反。
3. Layer 1 只在启动时生效（ADR-0030 已记录）；能力变 Ready 后 UI 需提示“新会话生效”。
4. 内置 Context7 的 `tool_names` 写的是 `get-library-docs`，上游当前工具名为 `query-docs`（见调研文档）——需修正。
5. 内置 AnySearch 只写匿名配置，缺 `X-Anysearch-Client` header（上游文档要求保留）【待核实：缺失时是否被拒】。

### 建议：扩展

修正 §5 的 1、2、4、5；把 HTTP MCP 客户端从 `commands/` 下沉到 `crates/capability` 或新 crate（`crates/*` 不依赖 tauri，可依赖 reqwest）。

## 6. 上下文注入

### 现状（已核实）

- `context_inject.rs`（76 行）：预算 800 token；层顺序 repo-map（≤ 1/2）→ 项目记忆（≤ 3/4，按工作区隔离）→ 全局记忆；任何失败不改提示词。
- `crates/context-compiler`：分层、带来源标签、按预算裁剪，有离线基准（30 任务 × 4 档预算，超出率 0）。
- `crates/memory`：每条记忆一份 Markdown + 每作用域 SQLite FTS5；`extract.rs` 只提取显式“记住：”（ADR-0029）。

### 与能力生态的关系

能力的 Layer 2 提示与 L5 上下文都前置到用户提示词，但走两条独立函数。**建议保持**，只需把 Layer 2 也纳入同一预算账本，避免两块合计超限【待核实：当前调用顺序与合计长度】。

## 7. 工具权限与审批

### 现状（已核实）

- `crates/runtime/src/approval/decide.rs`：唯一决策函数 `decide`，求值顺序 Hardcoded → PathRule → SessionOverride → ToolRule → Annotation → Mode → Default（ADR-0018）。
- `crates/tool-system/src/permission.rs`：`ToolPermissionManager` 只填 `DecisionInput` 再调 `decide`；`readOnlyHint` → Allow，`destructiveHint` → Ask。
- `ToolGateway::invoke`（ADR-0017）：schema 校验 → 权限 → 带超时执行 → 统一审计；Ask 进入宿主审批卡，最长阻塞 120 s。
- 设置页：`approval-section.tsx`、`path-rules-section.tsx`。

### 缺口

1. 规则粒度是“工具”，没有“能力”或“MCP 服务器”粒度；一个浏览器 MCP 可能有 20+ 工具。
2. OMP 自己执行的 MCP 工具走 OMP 的审批，不经过 `ToolGateway`；`decide` 只覆盖宿主工具和路径审批卡【待核实：OMP 的 MCP 工具调用是否全部触发 `extension_ui_request` 审批】。
3. `Policy.consent` 只是提示文本（ADR-0030 已声明），没有映射到实际规则。

### 建议：扩展

在 ToolRule 阶段支持 `mcp:<server>/*` 前缀模式；能力安装时按清单生成**建议**规则，由用户确认后写入，不自动放行（规则 4）。

## 8. 设置页

### 现状（已核实）

`features/settings/ui/` 下有 agents、appearance、approval、custom-provider、diagnostics、expression、general、hooks、login、mcp、models、path-rules、personality、skills 等分区；`model/curated.ts` 从 OMP 约 688 项配置中挑选可见项并给中文标签。

### 建议：新增“能力中心”分组

MCP 页与 Skills 页保留为“高级/原始配置”；能力中心展示清单、状态机、四项检查结果和失败原因，五种状态全覆盖（设计规则 9）。

## 9. 首启向导

### 现状（已核实）

`features/setup/model/wizard-state.ts`：detecting → missing / version-mismatch → obtaining → verifying → installed → configuring → choosing-mode → done，失败进 `error` 并记住 `failedStep`，重试回到原步骤；`onboarding/ui/welcome-tour.tsx` 为引导。

### 建议：扩展

在 `choosing-mode` 之后加一个**可跳过**的“推荐能力”步骤，默认只勾选零密钥、只读的能力（如 AnySearch 匿名、Context7 匿名）；状态机沿用现有重试语义。

## 10. 第三方安装机制

### 现状（已核实）

- `commands/runtime_download.rs` + `minds_runtime::download`：只下载 OMP 本体；版本来自 `runtime.lock`；落在 `<app_data>/runtimes/<version>/`，不进 `~/.omp`；SHA-256 校验，损坏残留删除；`started` / `finished` 事件。
- 能力安装目前只有“写一条远程 MCP 配置”这一种。

### 缺口

没有 npm/npx、安装包（ego lite 的 `.exe`）、Skill 仓库的安装器；没有 Node 是否存在的检测【待核实：OMP 自带 Bun 能否代替 npx】。

### 建议：新建，但复用 download 的规则

安装器分三类：远程 MCP（只写配置）、包管理器命令（展示完整命令、用户确认后执行）、外部安装包（只打开官方下载页，不静默安装）。校验和与“不写 `~/.omp`”原则沿用 `download.rs`。

## 11. 密钥存储

### 现状（已核实）

- 未发现 keyring / Windows Credential Manager 依赖（`src-tauri/Cargo.toml` 依赖列表中没有）。
- `crates/runtime-omp/src/providers.rs`：provider `apiKey` 明文写入 OMP 的 `models.yml`。
- MCP headers（含 `Authorization`）明文写入 `mcp.json`。
- 日志侧有 `logging::redact`（见 §12），只防泄漏到日志，不解决落盘。

### 建议：新建

- 新增宿主侧密钥存储（Windows Credential Manager / macOS Keychain），能力清单只保存引用。
- 投递方式优先用 OMP 支持的环境变量展开（如 `${env:...}`）【待核实：OMP `mcp.json` 是否支持 header 中的环境变量展开】；不支持时才明文写入，并在 UI 明确告知。

## 12. 日志与诊断

### 现状（已核实）

`apps/desktop/src-tauri/src/logging.rs`：`init` / `info` / `warn` / `error`；`redact` 按形态识别 `sk-`、`ghp_`、`github_pat_`、`xoxb-`、`AIza`、≥32 位随机串及 `key=`/`token:`/`Authorization:` 后一个 token；`diagnostics_report` 生成可读的纯文本报告；UI 有 `diagnostics-section.tsx`。能力注入已打点（`capability` / `context` scope）。

### 建议：扩展

诊断报告追加能力注册表摘要（id、状态、失败检查），不含密钥与 header 值。

## 13. Windows 进程管理

### 现状（已核实）

- `crates/runtime/src/console.rs::hide_window`：`CREATE_NO_WINDOW`，所有 CLI 子进程统一使用。
- `crates/tool-system` 脚本执行：超时 kill 并回收；`runtime-omp/src/lib.rs` 多处 `child.kill()`。
- **没有 Job Object**（ADR-0017 备选方案中明确未做）。

### 缺口

`npx` 启动的 MCP 是 `cmd → node → 子进程` 进程树，`child.kill()` 只杀顶层，Windows 上会残留 node / Chromium。`StdioMcpClient::spawn` 是否设置 `hide_window`【待核实】。

### 建议：补进程树回收

为能力验证起的子进程使用 Job Object（`KILL_ON_JOB_CLOSE`），放在 `crates/runtime` 的 console 模块旁；注意 `unsafe_code = forbid`，需选用安全封装的 crate 并登记第三方声明。

## 14. 与 repo-map / code-intel 的重叠

### 现状（已核实）

`crates/repo-map`（tree-sitter + 个性化 PageRank + token 预算）与 `crates/code-intel`（`SymbolIndex`，结构层）；以 HostTool `repo_map` 与 `get_repo_map` 暴露，并已进入 L5 上下文（ADR-0023）。

### 结论

- Repomix（整仓打包为单文件）与 repo-map 目标重叠但取向相反：前者全量、后者按预算精选。**不建议默认引入**，最多作为“导出给外部模型”的可选能力。
- Context7 提供的是第三方库文档，与 repo-map（项目内部结构）互补，不重叠。

## 15. 落地顺序建议

1. 修正 `capability_inject` 的原子写与解析失败处理；修正 Context7 工具名。
2. 下沉 HTTP MCP 客户端，补 stdio 的 args/env，统一用于四项检查。
3. 密钥存储与环境变量投递。
4. 能力中心设置分组与向导步骤。
5. 包管理器 / 外部安装包安装器与进程树回收。
