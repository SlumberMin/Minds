# 智能能力层架构（Phase 0 第三份产物）

> 日期：2026-12-11。性质：架构设计，只写文档，未改代码、未运行 cargo。
> 依据：[intelligence-layer-audit.md](intelligence-layer-audit.md)（下称**审计**）、[../research/intelligence-layer-landscape.md](../research/intelligence-layer-landscape.md)（下称**全景**）、research/18–21、ADR 0001–0016。
> 标注约定：**【证据】** 后跟出处 = 引用前两份文档或源码 grep；**【推断】** = 本文推导，未经源码或一手资料核实；**【待核实】** = 落地前必须先拿到一手证据。
> 本文不引入新的事实性断言；所有许可证、版本均转引全景当日核实结果。

---

## 1. 目标、非目标与约束

### 1.1 目标

| #   | 目标                                                                         | 可度量口径                                  |
| --- | ---------------------------------------------------------------------------- | ------------------------------------------- |
| G1  | 让 Agent 在 Minds 内完成工程任务的**成功率与可信度**提升                     | 基准任务集通过率、证据覆盖率（§4.14）       |
| G2  | 所有工具调用走**单一安全决策点**，有审计                                     | HostTool 调用审计覆盖率 = 100%              |
| G3  | 给 OMP 提供 OMP 自身没有的智能：仓库形状、代码语义、记忆、证据门禁、持久任务 | 每项以 Native HostTool 或旁路观察者形式可见 |
| G4  | 智能层可独立降级：任一模块失败不影响基础会话                                 | 故障注入测试：模块 panic/超时后会话仍可提交 |

### 1.2 非目标

- 不替代 OMP 的推理循环、压缩、子代理调度、会话持久化（ADR-0001/0013）。
- 不改写 OMP 内部上下文（审计 §7：只能在“宿主命令前”与“事件后”两侧作用）。
- 不做自有 Agent 框架（Letta / browser-use 类自带循环的方案只借鉴，全景 §1.4、§3）。
- 不内嵌或打包 AGPL / BSL / ELv2 组件（OpenViking、Restate Server、Phoenix，全景 §0）。
- 不在产品运行时引入 Python。

### 1.3 架构约束

| 约束                                      | 来源                                        | 对本层的含义                                                                       |
| ----------------------------------------- | ------------------------------------------- | ---------------------------------------------------------------------------------- |
| OMP 只走官方接口（`--mode rpc-ui` + CLI） | AGENTS.md 规则 1                            | 注入只能用 CLI 参数、HostTool、agent 目录文件、`omp config`                        |
| 不解析终端输出                            | 规则 2                                      | Evidence Gate 只吃退出码/结构化报告，不吃 stdout 文本语义                          |
| OMP wire 类型隔离                         | 规则 3                                      | 新 crate 只依赖 `crates/runtime` 的领域类型；`omp-rpc` 类型止步于 `runtime-omp`    |
| 不破坏用户 OMP                            | 规则 4                                      | 策略文件写入 Minds 自有目录或合并写；不替用户放行工具                              |
| `crates/*` 不依赖 tauri                   | 规则 5                                      | 所有智能 crate 纯 Rust，Tauri 只在 `src-tauri` 装配                                |
| 无 `any`、边界校验                        | 规则 6                                      | TS 领域类型用 zod/手写守卫在 `bridge/` 校验                                        |
| 第三方登记                                | 规则 7                                      | tree-sitter grammar、Aider `queries/*.scm` 进 `THIRD-PARTY-NOTICES.md`             |
| 先复用                                    | 规则 8                                      | 每个模块先对照全景 §8 决策表                                                       |
| Capabilities 协商                         | 审计 §2：现为适配器**单向声明**，8 个布尔位 | 新增能力位须由适配器声明、宿主按位降级；本层新增“宿主侧能力”另立注册表（见 §4.11） |

---

## 2. 前置条件：Phase 0.5「安全收口」

审计 §6、§8 列出的缺陷意味着：**在当前状态下新增任何 HostTool 都会扩大未受控面**。因此 Phase 0.5 是所有后续阶段的硬前置。

| ID  | 缺陷                                                    | 证据（审计）                                                          | 收口动作                                                                                    | 验收                                                             |
| --- | ------------------------------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| S1  | 两套工具装配，权限状态不共享                            | §2、§6：`src-tauri/tool_system.rs:48-71` vs `host-tools/lib.rs:27-48` | 单一 `MtsState`，host-tools 通过引用注入，不再自建 registry                                 | 工具页修改权限后，OMP 下一次 HostTool 调用读到新规则（集成测试） |
| S2  | `execute_tool` 不检查权限、无超时                       | §6：`commands/tools.rs:187`                                           | 改走与 HostTool 相同的执行入口 `ToolGateway::invoke`（§4.11）                               | 被拒工具手动执行返回 Denied；测试覆盖                            |
| S3  | OMP 路径（HostTool）不写审计                            | §3、§8.2                                                              | `ToolGateway` 统一写 `audit_log`                                                            | 审计覆盖率 = 100%（手动 + OMP）                                  |
| S4  | `Ask` 不进宿主审批 UI；`check` 忽略参数；会话 id 硬编码 | §6：`omp_bridge.rs:83-87`、`permission.rs:114`                        | `Ask` 挂起回调 → 宿主审批卡 → 恢复；`check(tool, args, ctx)` 接收参数与真实 session id      | 端到端：Ask 弹卡，拒绝后模型收到结构化拒绝                       |
| S5  | 超时只是声明                                            | §8.1：`script.rs:77-93`、`executor.rs:197-200`                        | 执行器强制超时 + kill 子进程 + 输出截断                                                     | 故障注入：`sleep 999` 脚本在 timeout 后被杀，进程表无残留        |
| S6  | `sandbox.rs` 名不副实                                   | §8.1                                                                  | 改名 `ManifestLimits`，或实现真实限制；文档写明“无进程隔离”                                 | 命名与行为一致（代码评审项）                                     |
| S7  | P9/P10 模块零调用                                       | §8.1                                                                  | version/trace/pipeline（后端）/testing feature-gate 或删除；`health` 禁止接线直到改探针协议 | `crates/tool-system/src` 外零调用的公开类型 = 0                  |
| S8  | 路径审批与工具权限两套模型                              | §6                                                                    | 合并到 `runtime::approval::evaluate` 单一决策点（research/21 §2.2）                         | 决策函数唯一；两类规则共用一张求值顺序表                         |

**阻塞矩阵**：S1–S5 阻塞 Phase 1 起的所有阶段；S8 阻塞 Phase 4（记忆写入）与 Phase 6（Computer Use）。S6/S7 可与 Phase 1 并行。

`NativeExecutor` 阻塞 `host_tool_call` 同步回调（审计 §7）：S5 同时要求长任务改为“立即返回句柄 + 后台任务”模式，否则 repo-map 首次构建会卡住 OMP 回合。【推断】

---

## 3. 分层架构

```
┌──────────────────────────────────────────────────────────────────────────┐
│ L6 React UI  apps/desktop/src/features/<域>/                              │
│   evidence/ (证据卡)  context/ (上下文面板)  memory/  tasks/ (任务中心)   │
│   policy/ (策略选择)  eval/ (仅开发构建)   —— 只认领域类型，零 OMP 感知   │
├──────────────────────────────────────────────────────────────────────────┤
│ L5 bridge    apps/desktop/src/bridge/  唯一 import @tauri-apps/api；边界校验 │
├──────────────────────────────────────────────────────────────────────────┤
│ L4 src-tauri 装配  commands/{evidence,context,memory,tasks,policy}.rs      │
│   MtsState(单例) · observer 链(TraceObserver ∥ EvidenceObserver ∥ ...)     │
│   SessionManager::submit 前置：PolicyResolver → ContextCompiler → Router  │
├──────────────────────────────────────────────────────────────────────────┤
│ L3 Rust Core crates（不依赖 tauri，不见 OMP wire 类型）                    │
│   既有：runtime(approval/hooks/stuck) tool-system host-tools agent-trace  │
│         workspace(checkpoints) git terminal                               │
│   新增：intelligence-policy  策略文件 + Task Contract + 加载器            │
│         verification         Claim/Evidence/Gate（复用 checks 逻辑）      │
│         repo-map             tree-sitter + PageRank                       │
│         code-intel           符号接口：结构层(ast-grep) + 语义层(LSP 客户端) │
│         memory               Markdown + SQLite FTS5                       │
│         context-compiler     分层组装 + 预算（research/20）               │
│         durable              SQLite 事件溯源 runs/steps/events（research/18） │
│         model-router         路由/回退/预算（research/19，后置）          │
│         forge-search         GitHub/Gitee/GitCode/GitLab/Gitea 适配 + 限流 │
├──────────────────────────────────────────────────────────────────────────┤
│ L2 Runtime Adapter  crates/runtime-omp → vendor/omp-rpc → omp --mode rpc-ui│
│   注入面：HostTool 注册 · --append-system-prompt · agent 目录 · omp config │
├──────────────────────────────────────────────────────────────────────────┤
│ L1 外部进程 / MCP / 服务                                                   │
│   LSP: rust-analyzer、TS 语言服务（懒启动）  Playwright MCP / Playwriter   │
│   可选 MCP: Mem0、Graphiti   OTLP 导出: Langfuse / Phoenix                 │
│   开发期: Promptfoo、Inspect AI（不进运行时）                             │
└──────────────────────────────────────────────────────────────────────────┘
```

依赖方向：`src-tauri → crates/{新增} → crates/runtime(领域类型)`；新增 crate 之间只允许 `context-compiler → {repo-map, memory, code-intel, intelligence-policy}`、`verification → {workspace, git, agent-trace}`。`checks.rs` 的检查逻辑当前位于 `src-tauri/commands/checks.rs`（审计 §4），需下沉到 `verification` 才能被 crate 复用【推断】。

---

## 4. 第十九节 14 个问题逐条回答

> 仓库内未找到名为“第十九节”的文档（grep 仅命中设计提案 §19 验收清单，主题无关）；以下按任务书列出的 14 问作答。【证据：grep 结果】

### 4.1 已有能力

| 能力域     | 已有                                                                                   | 状态（审计 §4）            |
| ---------- | -------------------------------------------------------------------------------------- | -------------------------- |
| 提示词分层 | `personality.rs:116 compose_personality` 静态拼接                                      | 部分                       |
| 审批       | `runtime/approval.rs:317/342` + 写前快照                                               | 生效                       |
| Hooks      | `runtime/hooks.rs:175/330`                                                             | 实现存在，接线位置【推断】 |
| 卡死检测   | `stuck.rs:184`，泵中运行                                                               | 生效                       |
| 追踪       | `agent-trace` SQLite，TurnYielded 落库                                                 | 生效                       |
| 项目检查   | `commands/checks.rs`：`presets_for / run_preset(root,preset,timeout) / review_changes` | 雏形，无门禁               |
| 会话检索   | `session_index.rs:121` 扫 OMP JSONL                                                    | 生效                       |
| 文本搜索   | `tool-developer/search.rs`                                                             | 生效                       |
| 浏览器     | `host-tools/web.rs` fetch/search；OMP 自带 `browser`                                   | 部分                       |
| 桌面原语   | `tool-desktop` ~2000 行                                                                | 存在，无循环               |
| 子代理     | OMP 编排 + `RuntimeEvent::Subagent` 展示                                               | 只读                       |
| 回归底座   | `runtime-synthetic` 剧本                                                               | 可用                       |
| 缺失       | Repo/Code/Doc Intelligence、Memory、Durable、Router、Evaluation                        | 缺失                       |

### 4.2 可直接复用（仓库内）

| 复用对象                                     | 用于                               | 改动量         |
| -------------------------------------------- | ---------------------------------- | -------------- |
| `omp_bridge::build_host_tools`               | 新智能工具的注册入口               | 零（收口后）   |
| observer 链（`session/open.rs:166-184`）     | EvidenceObserver、评测录制、自诊断 | 新增并列观察者 |
| `SessionManager::submit`（`session.rs:393`） | Policy/Context/Router 前处理       | 插入前置钩子   |
| `checks.rs`                                  | Evidence 来源：退出码 + 耗时       | 下沉为 crate   |
| `agent-trace` storage                        | Evidence 落库、评测数据源          | 新增表         |
| `workspace/checkpoints.rs`                   | git diff 证据、回滚                | 零             |
| `session_index`                              | 记忆检索候选源                     | 零             |
| `runtime-synthetic`                          | 契约测试与评测驱动                 | 新剧本         |
| `compose_personality`                        | 五层提示词中的 L1/L2               | 拆分重构       |

### 4.3 引入开源（转引全景 §8）

| 组件                                          | 许可证                                                    | 形态                | 用途                                   |
| --------------------------------------------- | --------------------------------------------------------- | ------------------- | -------------------------------------- |
| tree-sitter 0.27.x + 各语言 grammar           | MIT（grammar 逐个登记）                                   | Rust 内嵌           | repo-map、符号大纲                     |
| ast-grep-core 0.51.x                          | MIT                                                       | Rust 内嵌           | 结构化查询；给 Agent 用走 `sg` CLI/MCP |
| Aider `queries/*.scm`                         | Apache-2.0                                                | 拷贝 + 登记         | tags 查询                              |
| rusqlite 0.44.x（FTS5、WAL）                  | MIT【待核实：全景未列 rusqlite 许可证】                   | Rust 内嵌           | memory、durable、evidence              |
| lsp-types 0.97（停更于 2024-06）              | 【待核实】                                                | Rust 内嵌（仅类型） | LSP 客户端；停更则自定义 serde 类型    |
| opentelemetry / -otlp / tracing-opentelemetry | 【待核实版本与许可】                                      | Rust 内嵌           | 可选 OTLP 导出                         |
| rust-analyzer、TS 语言服务                    | Apache-2.0（RA 双许可待核实）                             | 外部进程            | 语义层                                 |
| Playwright MCP                                | Apache-2.0                                                | 外部 MCP            | 浏览器                                 |
| Playwriter                                    | MIT                                                       | 外部 MCP（默认关）  | 使用用户浏览器                         |
| Mem0 / Graphiti                               | Apache-2.0                                                | 可选外部 MCP        | 高级记忆                               |
| Promptfoo / Inspect AI                        | MIT / MIT                                                 | 开发期工具          | 评测                                   |
| 禁止内嵌                                      | OpenViking AGPL-3.0、Restate Server BSL 1.1、Phoenix ELv2 | —                   | 仅借鉴 / 用户自选导出端                |

### 4.4 必须自研

| 模块                                            | 理由（全景）                                               |
| ----------------------------------------------- | ---------------------------------------------------------- |
| intelligence-policy（策略文件 + Task Contract） | 无现成件；与 OMP 注入面强绑定                              |
| verification / Evidence Gate                    | 需对接 Minds 自有 checks、trace、checkpoints               |
| repo-map（PageRank + 预算裁剪）                 | Aider 为 Python，不可内嵌（§1.2）                          |
| memory                                          | Markdown 可读可改 + FTS5；外部方案依赖 Python/图库（§1.9） |
| context-compiler                                | 预算与分层需与 OMP 注入面联动                              |
| durable                                         | Temporal 过重、LangGraph 非 Rust、Restate BSL（§5）        |
| forge-search                                    | 各平台限流/认证差异大（§7）                                |
| ToolGateway（统一执行入口）                     | 安全收口产物                                               |

### 4.5 做成 MCP

原则：**Minds 自有能力默认做 Native HostTool**（审计 §5.3，零进程开销、可走统一审批）；只有“外部生态、用户自选、或非 Rust 实现”才走 MCP。

| 做成 / 接入 MCP                 | 理由                                                        |
| ------------------------------- | ----------------------------------------------------------- |
| Playwright MCP、Playwriter      | 外部生态，零代码                                            |
| Mem0、Graphiti                  | Python 依赖，仅可选                                         |
| ast-grep 改写（`sg`）           | 已有 CLI/MCP 形态                                           |
| GitHub 官方 MCP（许可证待核实） | forge-search 之外的备选                                     |
| repo-map / memory 的 MCP 外壳   | **可选**，仅为让其他 harness 复用；【推断】Phase 6 之后再议 |

### 4.6 做成 Skill

| Skill                                            | 内容                                                              | 依赖                |
| ------------------------------------------------ | ----------------------------------------------------------------- | ------------------- |
| `explore-readonly`                               | FastContext 思路：只读探索子代理，只回传 `file:line`（全景 §1.8） | OMP `task`          |
| `verify-before-done`                             | 指导模型调用 `evidence.submit`、不得自称完成                      | verification        |
| `debug-loop` / `refactor-safely` / `write-tests` | 按任务类型的推理策略说明                                          | intelligence-policy |
| `use-forge-search`                               | 限流意识、无令牌时不重试                                          | forge-search        |

Skill 走 OMP 现有 skills 机制（`runtime-omp/skills.rs`），Minds 只分发文件、不改语义（规则 4）。Skill 是“告诉模型何时用工具”，工具本身仍是 HostTool。

### 4.7 属于 Rust Core

§3 L3 全部新增 crate，外加：统一安全决策（`runtime::approval`）、ToolGateway（`tool-system`）、Capability Registry（research/21 §5）。

### 4.8 属于 Runtime Adapter（`runtime-omp`）

| 职责                                                                 | 说明                        |
| -------------------------------------------------------------------- | --------------------------- |
| 把 `PolicyBundle` 翻译为 OMP 注入（CLI 参数 / agent 目录文件）       | 唯一知道 OMP 注入方式的地方 |
| HostTool 回调中的 Ask 挂起/恢复                                      | S4                          |
| 新能力位声明（如 `append_system_prompt`、`host_tool_async`）         | Capabilities 扩展           |
| 从 RPC 帧提取 tool 结果中的退出码（若 OMP 提供结构化字段）【待核实】 | 供 Evidence                 |

### 4.9 属于 React UI

| 功能域              | 内容                                                  |
| ------------------- | ----------------------------------------------------- |
| `features/evidence` | 回合结束证据卡：声明 → 证据 → 状态（满足/缺失/冲突）  |
| `features/context`  | 本回合注入了什么、各层 token 占比（research/20 §8.1） |
| `features/memory`   | 记忆列表、编辑、失效                                  |
| `features/tasks`    | 后台任务中心（research/18 §9）                        |
| `features/policy`   | 任务类型选择 / 自动检测结果覆写                       |
| 审批卡增强          | 显示维度与 Allowance 作用域（research/21 §7.3）       |

五种状态（空/加载/错误/部分/正常）全覆盖，交付前 `bun run design:lint`（规则 9）。

### 4.10 需要后台任务

| 后台任务                  | 触发                              | 落点                       |
| ------------------------- | --------------------------------- | -------------------------- |
| repo-map 首建与增量更新   | 打开工作区 / 文件变更（debounce） | durable 队列               |
| LSP 懒启动与保活          | 首次语义查询                      | code-intel 进程管理        |
| 会话总结 → 记忆提取       | SessionSettled                    | memory（research/20 §5.5） |
| 长检查（全量测试）        | Evidence 需要但耗时超过回调预算   | durable；HostTool 返回句柄 |
| forge-search 限流退避重试 | 429 / `x-ratelimit-remaining=0`   | durable（仅幂等请求）      |
| 后台 Prompt 执行          | 用户从对话创建任务                | research/18 Phase 1        |

### 4.11 模块接口草案

```rust
// crates/tool-system —— 安全收口后的唯一执行入口
pub trait ToolGateway: Send + Sync {
    fn invoke(&self, call: ToolCall, ctx: CallContext) -> Result<ToolHandle, GatewayError>;
}
pub struct CallContext { pub session_id: SessionId, pub origin: Origin /* Agent | Manual */,
                         pub deadline: Duration, pub max_output: usize }
pub enum Verdict { Allow, Deny { reason: String }, Ask { prompt: ApprovalPrompt } }

// crates/intelligence-policy
pub enum TaskKind { Explore, Implement, Debug, Refactor, Review, Docs, Ops }
pub struct TaskContract {
    pub kind: TaskKind,
    pub goal: String,
    pub acceptance: Vec<ClaimSpec>,      // 完成前必须满足的声明
    pub constraints: Vec<String>,        // 例：不得改公共 API
    pub budget: Budget,                  // token / 时间 / 工具调用数
    pub policy_ref: PolicyId,
}
pub trait PolicyResolver { fn resolve(&self, input: &SubmitInput) -> PolicyBundle; }
pub struct PolicyBundle { pub stable_prefix: String, pub task_layer: String,
                          pub contract: TaskContract, pub skills: Vec<SkillRef> }

// crates/verification
pub enum ClaimKind { TestsPass, BuildOk, LintClean, FileChanged, NoUnrelatedChange, BehaviorReproduced }
pub enum EvidenceSource { ExitCode { cmd: String, code: i32 }, TestReport { passed: u32, failed: u32 },
                          GitDiff { files: Vec<PathBuf> }, TraceSpan { span_id: String } }
pub enum GateStatus { Satisfied, Missing, Contradicted, Stale }
pub trait EvidenceProvider { fn collect(&self, claim: &ClaimSpec, ws: &Path) -> Vec<Evidence>; }
pub trait EvidenceGate { fn judge(&self, contract: &TaskContract, ev: &[Evidence]) -> GateReport; }

// crates/repo-map / code-intel
pub trait RepoMap { fn render(&self, focus: &[PathBuf], token_budget: usize) -> RepoMapView; }
pub trait SymbolIndex {
    fn outline(&self, file: &Path) -> Vec<Symbol>;
    fn definition(&self, at: Location) -> Option<Location>;   // LSP 优先，tree-sitter 兜底
    fn references(&self, at: Location) -> Vec<Location>;
    fn precision(&self) -> Precision; // Structural | Semantic
}

// crates/memory
pub trait MemoryStore {
    fn search(&self, q: &str, scope: Scope, k: usize) -> Vec<MemoryHit>;
    fn upsert(&self, m: MemoryDraft) -> MemoryOp; // Add | Update | Invalidate | Noop（借鉴 Mem0）
}

// crates/context-compiler
pub trait ContextCompiler { fn compile(&self, req: CompileRequest) -> CompiledContext; } // 含各层 token 账

// crates/durable
pub trait DurableQueue {
    fn enqueue(&self, job: JobSpec) -> RunId;               // JobSpec.idempotency_key 必填
    fn resume_incomplete(&self) -> Vec<RunId>;              // 启动时调用
}

// crates/forge-search
pub trait ForgeSearch {
    fn capabilities(&self) -> ForgeCaps; // code_search_requires_auth 等
    fn search_repos(&self, q: &Query) -> Result<Page<Repo>, ForgeError>;
    fn search_code(&self, q: &Query) -> Result<Page<CodeHit>, ForgeError>;
}
```

```ts
// packages/ 或 features/*/model —— 领域类型，bridge 处校验
export type TaskKind = "explore" | "implement" | "debug" | "refactor" | "review" | "docs" | "ops";
export type GateStatus = "satisfied" | "missing" | "contradicted" | "stale";
export interface EvidenceItem {
	claim: string;
	source: "exit-code" | "test-report" | "git-diff" | "trace";
	detail: string;
	at: string;
}
export interface GateReport {
	turnId: string;
	overall: GateStatus;
	items: EvidenceItem[];
}
export interface ContextLedger {
	layers: { name: string; tokens: number }[];
	budget: number;
}
```

### 4.12 最小可行实施顺序

| 阶段 | 内容                                                                           | 前置   | 理由                                          |
| ---- | ------------------------------------------------------------------------------ | ------ | --------------------------------------------- |
| 0.5  | 安全收口 S1–S8                                                                 | —      | 硬前置（§2）                                  |
| 1    | intelligence-policy（五层 + Task Contract）+ verification（Evidence Gate MVP） | 0.5    | 改动最小、直接对 G1 起作用；仅需观察者 + 注入 |
| 2    | 评测基线（基准任务集 + Promptfoo/Inspect）                                     | 1      | 后续每阶段都要前后对比；**先量后改**          |
| 3    | repo-map + code-intel 结构层                                                   | 0.5、2 | tree-sitter 内嵌，无外部依赖                  |
| 4    | memory + context-compiler                                                      | 3、S8  | 依赖 repo-map 作为一层                        |
| 5    | durable（后台任务）+ code-intel 语义层（LSP）                                  | 4      | LSP 进程与长任务需要队列                      |
| 6    | forge-search、Browser Compose、Model Router、Computer Use 循环                 | 5、S8  | 外部依赖多、风险高，最后做                    |

### 4.13 每阶段验收条件

| 阶段 | 可度量验收                                                                                                                                                                    |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.5  | 审计覆盖率 100%；被拒工具两条路径都拒；超时测试无残留进程；零调用公开类型 = 0；`bun run check:all` 绿                                                                         |
| 1    | 7 种 TaskKind 各有策略文件；注入后 stable_prefix 字节稳定（同输入哈希一致）；EvidenceGate 对 6 种 ClaimKind 各有单测；runtime-synthetic 剧本中“谎报测试通过”被判 Contradicted |
| 2    | 基准集 ≥ 30 任务、覆盖 7 类；基线成绩入库且可重放；同一提交重复运行通过率方差 ≤ 5 个百分点【推断阈值，待基线确定】                                                            |
| 3    | Minds 仓库 repo-map 首建 ≤ 10 s、增量 ≤ 500 ms【推断目标】；在 1k token 预算内输出；定义跳转结构层召回在标注集上 ≥ 80%                                                        |
| 4    | 注入预算严格不超（超出率 0）；记忆检索按项目隔离测试通过（OWASP LLM08）；基准集 token 消耗下降且通过率不降                                                                    |
| 5    | kill 主进程后重启，未完成 run 100% 恢复或显式标为失败；非幂等 step 不自动重试（07 C10）；LSP 冷启动不阻塞 HostTool 回调                                                       |
| 6    | forge-search 遵守 `x-ratelimit-*`，无令牌时 code search 在 UI 明示不可用；浏览器 MCP 默认隔离 profile                                                                         |

### 4.14 如何证明能力提升

**基准任务集**（`eval/` 目录，仅开发期；位置需 ADR 确认）：

| 类别       | 例                | 判定                               |
| ---------- | ----------------- | ---------------------------------- |
| Explore    | “X 在哪里被调用”  | 标注 file:line 集合，算精确率/召回 |
| Implement  | 小功能 + 已有测试 | 隐藏测试退出码                     |
| Debug      | 注入已知缺陷      | 失败测试转绿 + diff 不越界         |
| Refactor   | 重命名 / 提取     | 全量测试绿 + 无关文件未改          |
| Review     | 给 diff 找问题    | 与标注缺陷对齐                     |
| Docs / Ops | 更新文档 / 改配置 | 规则检查脚本                       |

**工具分工**（全景 §2.3–2.4）：Promptfoo 管策略文件/提示词回归（YAML 断言，CI 可选门禁）；Inspect AI 管端到端 Agent 任务（Dataset + Solver=驱动 Minds/OMP + Scorer=退出码与 diff）。驱动方式【待核实】：Inspect 调用 `omp` 还是驱动 Minds 无头模式，需 ADR 决定（见开放问题 Q5）。

**前后对比指标**：

| 指标                       | 定义                                       | 期望方向 |
| -------------------------- | ------------------------------------------ | -------- |
| 任务通过率                 | 判定通过 / 总数                            | ↑        |
| 证据覆盖率                 | 有 Satisfied 证据的完成声明 / 全部完成声明 | ↑        |
| 谎报率                     | 声称完成但 Gate=Contradicted / 声称完成    | ↓        |
| 每任务 token               | trace 中 usage 汇总（TurnYielded）         | ↓        |
| 每任务工具调用数、墙钟时间 | agent-trace spans                          | ↓        |
| 越界修改率                 | diff 中非目标文件占比                      | ↓        |
| 卡死触发次数               | stuck 五模式计数                           | ↓        |

每阶段合入前须附“基线 vs 新版”对比表，样本 ≥ 3 次重复取中位数。

---

## 5. 五层提示词与 Reasoning Policy 落地

### 5.1 五层

| 层            | 内容                                   | 来源                                 | 变化频率     | 缓存     |
| ------------- | -------------------------------------- | ------------------------------------ | ------------ | -------- |
| L1 身份       | IDENTITY、不变规则                     | 现 `compose_personality` 的 IDENTITY | 版本级       | 稳定前缀 |
| L2 风格/偏好  | styles/<style> + prefs + REVIEW_LEVEL  | 现有 personality                     | 用户改设置时 | 稳定前缀 |
| L3 项目       | 项目 AGENTS.md 摘要、技术栈、命令      | 工作区                               | 工作区级     | 稳定前缀 |
| L4 任务策略   | 按 TaskKind 的推理策略 + Task Contract | `policies/<kind>.md`                 | 每任务       | 动态     |
| L5 回合上下文 | repo-map 片段、记忆命中、证据缺口提示  | context-compiler                     | 每回合       | 动态     |

原则（07 A5/A6，审计 §4）：**稳定前缀与动态正文分离**；不堆长 system prompt，L4/L5 按需加载。

### 5.2 策略文件

```
<Minds 数据目录>/policies/          # Minds 自有目录，不写 ~/.omp 语义（规则 4）
  _base.md                          # 适用所有任务的推理规则（先查证再断言、证据先于完成）
  explore.md  implement.md  debug.md  refactor.md  review.md  docs.md  ops.md
  policy.toml                       # kind → 文件、默认 acceptance、预算、推荐 skills
```

每个策略文件 ≤ 60 行【推断目标】；`policy.toml` 示例：

```toml
[kind.debug]
file = "debug.md"
acceptance = ["BehaviorReproduced", "TestsPass", "NoUnrelatedChange"]
budget = { tool_calls = 60, minutes = 30 }
skills = ["debug-loop", "verify-before-done"]
```

TaskKind 识别：用户显式选择优先；否则规则匹配（关键词 + 是否有失败测试），**不调用 LLM 分类**【推断：避免额外成本，research/19 §7.2 的自动检测可复用】。

### 5.3 经 OMP 注入的方式

| 通道                                          | 证据                                                                               | 适用层                 | 状态                                                       |
| --------------------------------------------- | ---------------------------------------------------------------------------------- | ---------------------- | ---------------------------------------------------------- |
| `--append-system-prompt` 启动参数             | `vendor/omp-rpc/src/launch.rs:33-34,68` 存在该字段；`runtime-omp` 中 grep 未见使用 | L1–L3（会话级）        | 通道存在【证据】；**每会话一次、回合中能否变更【待核实】** |
| agent 目录文件（现 personality 写法）         | 审计 §3：`compose_personality` 写入 OMP agent 目录                                 | L1–L2                  | 已在用【证据】                                             |
| 用户消息前缀（submit 前拼接 Task Contract）   | 只用到 `submit`，官方路径                                                          | L4–L5（回合级）        | 可行【推断】；会进入对话历史与压缩，需评估                 |
| HostTool 拉取（`policy.get` / `context.get`） | `build_host_tools` 注册入口                                                        | L4–L5（按需）          | 可行【推断】；依赖模型主动调用                             |
| OMP Skills                                    | `runtime-omp/skills.rs`                                                            | 策略说明               | 已在用【证据】                                             |
| `SessionState.systemPrompt` 字段              | `wire.rs:3181` 仅为读取的状态字段                                                  | 只读校验：确认注入生效 | 可用于验收【证据】                                         |

**推荐组合**【推断，需 ADR】：L1–L3 走 `--append-system-prompt`（稳定前缀），L4 走首条用户消息中的结构化 `<task-contract>` 块，L5 走 HostTool 按需拉取 + 少量前缀注入。注入后用 `SessionState.systemPrompt` 校验 L1–L3 已生效。

---

## 6. Evidence Gate 设计

### 6.1 声明 → 证据

| ClaimKind          | 合格证据                                   | 来源（复用）                                                           | 不合格                 |
| ------------------ | ------------------------------------------ | ---------------------------------------------------------------------- | ---------------------- |
| TestsPass          | 测试命令退出码 0 + 报告 failed=0           | `checks.rs::run_preset` 的 `CheckResult`（字段含退出码与否【待核实】） | 模型文本“测试已通过”   |
| BuildOk            | 构建命令退出码 0                           | 同上                                                                   | —                      |
| LintClean          | lint 退出码 0                              | 同上（`presets_for` 识别项目类型）                                     | —                      |
| FileChanged        | git diff 含目标路径                        | `crates/git`、`workspace/checkpoints.rs`                               | 模型自述               |
| NoUnrelatedChange  | diff 文件 ⊆ Contract 允许集合              | `checks.rs::review_changes` + git                                      | —                      |
| BehaviorReproduced | 修复前失败、修复后成功的同一命令两次退出码 | checkpoints 前后两次 run                                               | 单次成功               |
| 任意               | 对应 trace span（时间戳在声明之前）        | `agent-trace` spans                                                    | 时间戳晚于声明 → Stale |

规则 2 约束：只看**退出码与结构化报告**（JUnit XML / `cargo test --message-format json` / vitest JSON reporter），不解析自由文本输出。报告格式解析器放 `verification`，每种一个模块。

### 6.2 流程

```
TurnYielded ──▶ EvidenceObserver（与 TraceObserver 并列，session/open.rs observer 链）
   │ 1. 读当前 TaskContract.acceptance
   │ 2. 从 agent-trace 本回合 spans 收集已发生的检查（零额外执行）
   │ 3. 缺失的声明：若 policy 允许自动补跑 → 入 durable 队列跑 checks；否则标 Missing
   │ 4. judge → GateReport，落 agent-trace 新表 evidence
   ▼
UI 证据卡；若 Missing/Contradicted 且模式=强制 → 下一回合前缀注入“证据缺口”提示（L5）
```

门禁强度三档：`advisory`（只显示）/ `nudge`（注入缺口提示）/ `block`（会话不标“完成”，UI 要求用户确认）。默认值见开放问题 Q3。

HostTool `evidence.submit(claim, command)` 让模型主动声明并由宿主执行命令取证——命令执行经 ToolGateway，受审批约束。

---

## 7. 风险、迁移成本、回滚

### 7.1 风险

| 风险                                                   | 概率          | 影响         | 缓解                                                                     |
| ------------------------------------------------------ | ------------- | ------------ | ------------------------------------------------------------------------ |
| OMP 注入面变化（`--append-system-prompt` 改名/语义变） | 中            | L1–L3 失效   | 能力位声明 + `SessionState.systemPrompt` 校验；失败降级到 agent 目录文件 |
| HostTool 同步回调被长任务阻塞                          | 高（审计 §7） | 回合卡死     | 句柄 + 后台任务；回调预算硬上限                                          |
| 提示词注入经记忆/repo 内容进入上下文（OWASP LLM01）    | 中            | 越权         | 注入内容加来源标签；记忆写入需审批（S8 后）                              |
| 门禁误判（报告格式不识别）                             | 中            | 用户信任下降 | 不识别 → `Missing` 而非 `Contradicted`；默认 advisory                    |
| tree-sitter grammar 体积与许可登记负担                 | 中            | 安装包膨胀   | 按语言 feature；首批 Rust/TS/JS/Python                                   |
| LSP 进程资源占用                                       | 中            | 卡顿         | 懒启动、空闲回收、每工作区上限 1                                         |
| 评测成本（真实模型调用）                               | 高            | 预算         | 小集合每 PR、全集合每周；synthetic 剧本覆盖确定性部分                    |
| 文档领先实现再次发生（审计 §8.2）                      | 中            | 债务         | 每阶段验收以测试与基准为准，不以文档为准                                 |

### 7.2 迁移成本（粗估，【推断】）

| 阶段 | 主要改动                                                         | 规模           |
| ---- | ---------------------------------------------------------------- | -------------- |
| 0.5  | tool-system、host-tools、omp_bridge、commands/tools.rs、approval | 中（重构为主） |
| 1    | 2 个新 crate + observer + 2 个前端域                             | 中             |
| 2    | eval 目录 + 脚本                                                 | 小             |
| 3    | 2 个新 crate + grammar 依赖                                      | 中             |
| 4    | 2 个新 crate + 记忆 UI                                           | 大             |
| 5    | durable + LSP 客户端                                             | 大             |
| 6    | 多个适配器                                                       | 中             |

### 7.3 回滚

| 机制                              | 说明                                                               |
| --------------------------------- | ------------------------------------------------------------------ |
| 每模块 Cargo feature + 运行时开关 | 关闭即退回审计时行为                                               |
| 观察者旁路                        | EvidenceObserver/评测录制失败只记日志（同 TraceObserver 现有策略） |
| 注入可撤                          | 策略文件在 Minds 目录，不写 OMP 语义；关闭后下一会话无注入         |
| 数据可丢弃                        | 新 SQLite 表独立文件或独立 schema 版本；回滚时删除不影响 OMP JSONL |
| Phase 0.5 例外                    | 安全收口**不提供回滚到不安全状态**的开关；只能代码 revert          |

---

## 8. 开放问题（需用户决策）

| #   | 问题                                  | 方案 A                                           | 方案 B                                                | 倾向【推断】                                           |
| --- | ------------------------------------- | ------------------------------------------------ | ----------------------------------------------------- | ------------------------------------------------------ |
| Q1  | L4 Task Contract 注入通道             | 首条用户消息结构化块：确定生效，但进入历史与压缩 | HostTool 按需拉取：不污染历史，但依赖模型主动调用     | A，配合 B 补充                                         |
| Q2  | 安全决策合并方向                      | 工具权限并入 `runtime::approval`（路径规则为主） | 路径审批并入 `tool-system::permission`                | A（approval 已真实生效）                               |
| Q3  | Evidence Gate 默认强度                | advisory：零打扰，提升有限                       | nudge：自动注入缺口提示，可能多一轮 token             | 先 A，基线后切 B                                       |
| Q4  | `checks.rs` 归属                      | 下沉到 `crates/verification`（可复用、可测）     | 保留在 src-tauri，verification 只定义 trait           | A                                                      |
| Q5  | 评测驱动对象                          | 直接驱动 `omp`：简单，但测不到 Minds 注入层      | Minds 无头模式：测全链路，需新增无头入口              | B（否则无法证明 Minds 带来的提升）                     |
| Q6  | 记忆存储形态                          | Markdown 为真相源 + FTS5 索引：用户可读可改      | SQLite 为真相源 + 导出 Markdown：一致性强             | A（全景 §1.9）                                         |
| Q7  | repo-map/memory 是否同时提供 MCP 外壳 | 只做 HostTool：简单，仅 OMP 可用                 | HostTool + MCP：其他 harness 复用，多一套进程与权限面 | A，Phase 6 后再议                                      |
| Q8  | 长任务策略                            | HostTool 返回句柄，模型轮询                      | 宿主后台跑完后以 Notice/下一回合前缀回送              | B（少一轮工具调用）【待核实 OMP 是否支持宿主主动插入】 |
| Q9  | TaskKind 识别                         | 规则匹配：零成本、可预测                         | 小模型分类：更准，有成本与延迟                        | A                                                      |

---

## 9. 建议新增 ADR（仅标题）

1. ADR-0017 安全收口：单一工具装配与 ToolGateway 统一执行入口
2. ADR-0018 统一安全决策点：路径审批与工具权限合并
3. ADR-0019 五层提示词与 OMP 注入通道选择
4. ADR-0020 Task Contract 与 Evidence Gate 语义及默认强度
5. ADR-0021 智能层新增 crate 划分与依赖方向
6. ADR-0022 评测体系：基准任务集、Promptfoo/Inspect 分工与驱动方式
7. ADR-0023 Repo Map 与代码智能：tree-sitter/ast-grep 内嵌 + LSP 外部进程
8. ADR-0024 记忆存储：Markdown 真相源 + SQLite FTS5
9. ADR-0025 持久执行：SQLite 事件溯源 vs 外部引擎（全景待办 2）
10. ADR-0026 第三方许可边界：禁止内嵌 AGPL/BSL/ELv2
11. ADR-0027 HostTool 长任务：句柄 + 后台任务模式
12. ADR-0028 托管平台搜索适配层与令牌存储
