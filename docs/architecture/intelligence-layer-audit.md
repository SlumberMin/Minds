# 智能能力层审计（只读）

> 日期：2026-12-11。性质：只读审计，未改代码、未运行 cargo。
> 标注约定：**【核实】** = 读过源码或 grep 结果直接确认；**【推断】** = 根据结构、命名或缺少调用点得出，未逐行跟踪执行。
> 行号以审计当天的 HEAD（`7a69527`）为准。

## 1. 范围与方法

- 读过的文档：`AGENTS.md`、`docs/architecture/{README,runtime-adapter,implementation-notes}.md`、`docs/research/{04,07,08}`、`docs/process/migration-plan.md`、ADR 0001–0016 目录。
- 读过的源码：`crates/runtime`（adapter/domain/approval/hooks/stuck）、`crates/runtime-omp`（lib/security/skills/agents/mcp/session_index）、`crates/tool-system`（全部 25 个模块的公开 API，重点读 executor/sandbox/security/health/pipeline/permission/omp_bridge/script）、`crates/host-tools`、`crates/workspace/checkpoints.rs`、`crates/agent-trace`、`apps/desktop/src-tauri/src/{tool_system,approval,session,trace_observer,logging}.rs` 与 `commands/{tools,approval,session,session/open,personality}.rs`，前端 `features/*/model/*store*.ts` 清单。
- 方法：对每个 MTS 公开类型做跨 crate 调用点搜索（排除 `crates/tool-system/src` 自身），以“有没有生产调用方”区分**执行层能力**与**仅数据结构**。
- 规模：`crates/*` Rust 约 2.7 万行（不含 vendor），加上 `src-tauri` 合计约 3.5 万行；`#[test]` 561 个（含 `src-tauri`）；前端 `*.test.ts(x)` 57 个；集成测试目录 `crates/git/tests`、`crates/runtime-omp/tests`、`crates/tool-system/tests`。【核实】

## 2. 现有架构概览

```
apps/desktop/src (React + Zustand, 19 个 store)
   │ 仅 bridge/ → Tauri IPC
apps/desktop/src-tauri  ── session.rs(泵/回放/卡死) · approval.rs(宿主审批) · trace_observer.rs · tool_system.rs(MtsState) · commands/*
   │
   ├─ crates/runtime ── RuntimeAdapter trait · domain(事件/能力) · approval(路径规则) · hooks · stuck · supervisor/pump/slots
   │     ├─ crates/runtime-omp ──▶ crates/vendor/omp-rpc ──▶ omp --mode rpc-ui
   │     │        └─ 启动时注入 crates/host-tools::build_tools()（HostTool）
   │     └─ crates/runtime-synthetic（剧本回放）
   ├─ crates/tool-system (MTS) ◀── tool-desktop · tool-developer · host-tools
   │        └─ agent-trace（SQLite traces/spans）
   ├─ crates/workspace（注册表 + checkpoints） · git · terminal(PTY)
   └─ glass-host / glass-broker（视觉，非本审计范围）
```

要点【核实】：

- `RuntimeAdapter`（`crates/runtime/src/adapter.rs:46-69`）只有 `descriptor/submit/query/take_events/shutdown`，`query` 默认 `Unsupported`（:56-59）。
- `Capabilities`（`domain.rs:36-47`）8 个布尔位；OMP 适配器报 `session_list:false, subagents:true, model_switch:true`（`runtime-omp/src/lib.rs:150-155`）。能力“协商”实为**适配器单向声明**，没有宿主侧按能力降级的统一机制（前端 `capability-store.ts` 存在，具体消费面【推断】有限）。
- 领域事件 `RuntimeEvent`（`domain.rs:643-`）：Bound / ModelChanged / CommandsAvailable / TurnStarted / MessageUpdated / ToolCall / UiRequested / TurnYielded(usage) / SessionSettled / Subagent / Notice / Stopped。
- **存在两套工具装配**：Tauri 侧 `tool_system::build()`（`src-tauri/src/tool_system.rs:48-71`，供工具页 UI 调用）与 OMP 侧 `minds_host_tools::build_tools()`（`host-tools/src/lib.rs:27-48`，由 `runtime-omp/src/lib.rs:283` 注入 OMP）。二者各自 new 一个 `ToolRegistry` 和 `ToolPermissionManager`，**状态不共享**。【核实】

## 3. 已实现能力（有执行层效果）

| 能力                       | 证据                                                                                                                                                                                                                       | 结论                                                                               |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 宿主侧审批复核（ADR-0012） | `commands/session.rs:157-169` 在回答审批前计算 `refusal` 并拒绝，写前调用 `approval::snapshot_before_write`；规则引擎 `crates/runtime/src/approval.rs:317 evaluate / :342 effective_decision`，路径 glob 与规范化 :227-290 | 【核实】真实生效：拒绝会阻止回答，写前快照落 `workspace/checkpoints.rs:102 record` |
| Hooks                      | `crates/runtime/src/hooks.rs:175 interpret / :330 run_hooks`                                                                                                                                                               | 【核实】实现存在；接入审批流的具体位置【推断】在 `approval::preview_for` 链路内    |
| 卡死检测（五模式）         | `runtime/src/stuck.rs:184 observe`，接线 `src-tauri/src/session.rs:486,516`                                                                                                                                                | 【核实】在泵循环中真实运行                                                         |
| 事件泵、合批、回放         | `session.rs:111-200`（observe/snapshot/replay，带 seq 与缺口检测），测试 :902-1046                                                                                                                                         | 【核实】内存环形缓冲，进程重启即失                                                 |
| Agent 追踪持久化           | `trace_observer.rs` + `agent-trace/storage.rs:77-108`（traces/spans/span_content 表），挂在 `commands/session/open.rs:173-184`                                                                                             | 【核实】TurnYielded 时落 SQLite，失败仅记日志                                      |
| 工具执行审计               | `tool-system/src/audit.rs:73 audit_log` 表；`commands/tools.rs:231-245` 写入                                                                                                                                               | 【核实】仅覆盖**工具页手动执行**路径，不覆盖 OMP 调用 HostTool 的路径              |
| HostTool 桥                | `tool-system/src/omp_bridge.rs:28-110`：schema 校验 → `perm.check` → 执行                                                                                                                                                  | 【核实】是 MTS 唯一进入 Agent 回路的通道，仅 Native 工具                           |
| 日志                       | `src-tauri/src/logging.rs:11-12,75,88`：轮转 + 凭据脱敏                                                                                                                                                                    | 【核实】                                                                           |
| MCP 安全                   | `runtime-omp/src/security.rs`：工具白名单 + 环境变量密钥黑名单，交给 OMP 前过滤                                                                                                                                            | 【核实】                                                                           |
| 人格/分层提示词            | `commands/personality.rs:116 compose_personality`：IDENTITY + styles/<style> + prefs + REVIEW_LEVEL 拼装                                                                                                                   | 【核实】静态拼接，写入 OMP agent 目录                                              |
| Skills / Agents / MCP 管理 | `runtime-omp/src/skills.rs:131 list,:178 set_ignored`；`agents.rs:245 discover,:302 set_disabled`；`mcp.rs:206-352 upsert/remove/set_enabled`                                                                              | 【核实】均走 `omp` CLI 或合并写配置，符合规则 4                                    |
| 会话索引/检索              | `runtime-omp/src/session_index.rs:121-131 refresh` 扫描 OMP JSONL                                                                                                                                                          | 【核实】                                                                           |
| 计算机操作原语             | `tool-desktop/src/{uia,input,screenshot,window,system}.rs`（约 2000 行）                                                                                                                                                   | 【核实】存在实现；是否被 OMP 实际调用取决于权限默认值【推断】                      |

## 4. 能力逐项判定

| 能力                                | 现状                     | 证据 / 说明                                                                                                                                                              |
| ----------------------------------- | ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Reasoning Policy / 分层提示词       | **部分**                 | 仅人格文件拼接（personality.rs:116）；无按任务类型切换的策略层，无稳定前缀/动态正文分离（07 A5/A6 未落地）。【核实】                                                     |
| Repository Intelligence             | **缺失**                 | 全仓 grep `repo.?map / tree.?sitter` 无命中（07 A8 规划的 `crates/repo-map` 未建）；`tool-developer/search.rs` 只是文本搜索。【核实】                                    |
| Code Intelligence                   | **缺失**                 | 无 LSP / 符号索引；Monaco 仅前端编辑。【核实】                                                                                                                           |
| Documentation Intelligence          | **缺失（工具文档除外）** | `tool-system/src/docs.rs` 只为工具生成 Markdown；无外部库文档按版本获取（07 A11）。【核实】                                                                              |
| Context Compiler & Memory           | **缺失**                 | 无 memory crate、无注入预算；压缩完全依赖 OMP。research/20 仅设计。【核实】                                                                                              |
| Verification Engine / Evidence Gate | **部分（雏形）**         | `commands/checks.rs`（354 行）可跑项目检查；没有“完成前必须出示证据”的门禁，也不与 TurnYielded 联动。【推断】                                                            |
| Observability & Self-Diagnosis      | **部分（较强）**         | 追踪落库 + 卡死检测 + 审计 + 日志【核实】；缺：HostTool 路径不进 audit、MTS 内部 `trace.rs` 与 `agent-trace` 双轨、无自诊断闭环（检测到卡死后仅 Notice）。               |
| Multi-Agent                         | **部分（只读展示）**     | `RuntimeEvent::Subagent`、`agents.rs` 发现/禁用；编排由 OMP 完成，Minds 无自有调度。【核实】                                                                             |
| Model Router                        | **缺失**                 | 只有 `HostCommand` 切模型 + providers 列表；无按任务/成本路由（research/19 仅设计）。【核实】                                                                            |
| Browser & Computer Use              | **部分**                 | 浏览器：仅 `web_fetch / web_search`（host-tools/web.rs，89 行），无 CDP/Playwright【核实】；Computer Use：tool-desktop 原语齐全，但无观察-动作循环与安全确认流【推断】。 |
| Security Engine                     | **部分，且分裂**         | 见 §8.1。审批路径规则真实生效；MTS 权限只在 HostTool 路径生效且不读用户规则；沙箱无隔离；密钥过滤仅 MCP env 与日志。                                                     |
| Durable Execution                   | **缺失**                 | 回放缓冲在内存（session.rs）；无可恢复任务队列、无步骤级 checkpoint/重试（research/18 仅设计）；事实来源是 OMP JSONL。【核实】                                           |
| Evaluation                          | **缺失**                 | 有合成适配器剧本（runtime-synthetic，344 行）可作回归底座；无 Agent 质量评测集或打分器。【核实】                                                                         |

## 5. 可扩展模块（接入点）

1. **`RuntimeAdapter` + `Capabilities`**（adapter.rs:46, domain.rs:36）：Model Router、Context Compiler 可作为“宿主命令前处理器”插在 `SessionManager::submit`（session.rs:393）之前，无需改适配器。
2. **事件泵 sink**（commands/session/open.rs:166-184 的 observer 链）：Evidence Gate、自诊断、评测录制都可作为与 `TraceObserver` 并列的旁路观察者。
3. **`omp_bridge::build_host_tools`**：新增智能工具（repo-map、memory、docs）最省力的入口——注册为 Native 工具即被 OMP 可见。
4. **`runtime-synthetic` 剧本**：评测与契约测试的现成驱动器。
5. **`approval::evaluate` + hooks**：Security Engine 统一后的唯一决策点候选。
6. **`session_index` + `agent-trace` SQLite**：Memory / 检索层可复用的存储基座（07 B5/B14）。

## 6. 需重构模块及原因（只报告，不改）

| 模块                                                            | 原因                                                                                                                                                                                                        |
| --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 双工具装配（`src-tauri/tool_system.rs` vs `host-tools/lib.rs`） | 两个 registry、两个 `ToolPermissionManager`；用户在工具页 `set_tool_permission`（commands/tools.rs:159-185）写入的规则**不会影响 OMP 实际调用的工具**。【核实】应合并为单一 MtsState 并由 host-tools 引用。 |
| `commands/tools.rs:187 execute_tool`                            | 直接 `state.executor.execute`，**完全不经 `permissions.check`**；`ExecutionContext` 未设超时；每次执行重新 `AuditLog::open`。【核实】                                                                       |
| `omp_bridge` 权限 `Ask` 分支（:83-87）                          | 返回文本 “Permission required” 给模型，而非走 Minds 审批 UI；`check` 忽略参数（permission.rs:114 `_args`），无法做路径级判定；会话 id 硬编码 `"omp-session"`。【核实】                                      |
| 安全决策分裂                                                    | 路径审批（runtime/approval.rs）与工具权限（tool-system/permission.rs）是两套模型、两套持久化、互不感知。                                                                                                    |
| 双追踪                                                          | `tool-system/src/trace.rs`（ExecutionTrace/TraceStore，内存）与 `agent-trace`（SQLite）并存，前者无调用方。                                                                                                 |
| 前后端双管道                                                    | 前端 `tools/model/pipeline-run.ts` 自行拓扑排序执行；后端 `pipeline.rs` 的 `PipelineExecutor` 无调用方。应只保留一个执行者。                                                                                |

## 7. 关键架构依赖

- **OMP 是推理、压缩、子代理、会话持久化的唯一提供者**（ADR-0001/0013）：Memory、Context Compiler、Durable Execution 若要做，只能在“宿主命令前”与“事件后”两侧做，不能侵入 OMP 回路——这限制了上下文编译的粒度（无法改写 OMP 的系统提示词以外的上下文）。【推断】
- **HostTool 是 Minds 影响 Agent 行为的主杠杆**：omp-rpc 的 `host_tool_call` 为同步回调，`NativeExecutor` 阻塞执行（executor.rs:174-233），长任务会阻塞该回调线程。
- **审批依赖 OMP 文本形态**（runtime-adapter.md §3.3，`Allow tool:` 前缀）：上游改字将退化为 `Confidence::Partial`。
- 依赖方向规则当前遵守良好：`crates/*` 未见依赖 tauri（grep 结果中 tauri 仅出现在 src-tauri）。【推断，未逐个读 Cargo.toml】

## 8. 技术债

### 8.1 MTS P9/P10 模块客观评估

跨 crate 调用点搜索结果：`PipelineExecutor`、`VersionManager`、`TraceStore/ExecutionTrace`、`MockExecutor`、`SecurityAuditor`、`HealthMonitor`、`SandboxExecutor` 在 `crates/tool-system/src` 之外**零调用**（仅 lib.rs 再导出）。【核实】

| 模块                    | 名义                  | 实际                                                                                                                                                                                                                                                  | 判定                                                                                     |
| ----------------------- | --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `sandbox.rs`（124 行）  | “隔离进程 + 资源限制” | `execute_sandboxed`（:50-77）只比较 manifest 声明的 `timeout_ms / max_output_bytes` 与配置，然后**原样调用内层执行器**；`allow_network / allow_filesystem` 字段从未被强制；无进程隔离、无输出截断、无超时杀进程；默认配置网络与文件全放行（:26-35）。 | **仅数据结构 + 声明校验，无执行层效果。** 命名具有误导性。                               |
| `security.rs`（195 行） | “扫描权限风险与漏洞”  | 根据 `annotations` 布尔位生成固定文案 findings（:63-120）；不看参数、不看依赖、不看代码。                                                                                                                                                             | **静态标签报告**，可作 UI 说明，不是安全引擎。                                           |
| `health.rs`（181 行）   | “可用性与性能监控”    | `check` 以**空参数 `{}` 真实执行工具**（:80-88），以错误字符串是否含 `timeout` 判 Degraded。                                                                                                                                                          | 未接线；**若接线有风险**：会对破坏性/输入控制类工具做真实调用。应改为 dry-run/探针协议。 |
| `pipeline.rs`（277 行） | 管道执行              | 顺序执行 stages、模板替换参数（:138-）；无并行、无失败策略、无权限检查。                                                                                                                                                                              | 可用但未使用；与前端实现重复。                                                           |
| `version.rs`（170 行）  | 版本切换/回滚         | 内存 map，无持久化，无调用方。                                                                                                                                                                                                                        | 数据结构。                                                                               |
| `trace.rs`（199 行）    | 执行追踪/断点         | 内存 store，`breakpoint` 只记录事件。                                                                                                                                                                                                                 | 数据结构，与 agent-trace 重复。                                                          |
| `testing.rs`（188 行）  | Mock 执行器           | 测试辅助。                                                                                                                                                                                                                                            | 合理，但应 `#[cfg(test)]` 或 dev feature 隔离，不应进公开 API。                          |

另：`script.rs:77-93` 使用 `wait_with_output()`，**无超时与 kill**；`NativeExecutor` 只在开始前检查取消（executor.rs:197-200），`with_timeout` 设置的超时不被强制。【核实】因此“超时”在 MTS 全链路都只是声明。

### 8.2 其他

- HostTool 调用不写 `audit_log`，审计页只能看到手动执行。【核实】
- `execute_tool` 中 `serde_json::to_value(...).unwrap_or(Value::Null)` 吞错误。【核实】
- 会话回放仅内存，主进程重启后依赖 OMP JSONL 重建（ADR-0013 已知取舍）。
- 前端 store 19 个，命名后缀不统一（`*-store.ts` 与 `*.store.ts` 混用，违反 AGENTS.md 命名约定）。【核实】
- 研究文档 18–21（后台任务、Model Router、Context Compiler、权限沙箱）已设计但无代码，存在“文档领先实现”的落差。

## 9. 推荐实施顺序

1. **安全收口（P0）**：合并双工具装配为单一 MtsState；`execute_tool` 加权限检查；`omp_bridge` 的 Ask 改走宿主审批 UI；HostTool 路径写审计；把 `sandbox` 改名或实现真实超时/输出截断/进程 kill。
2. **统一安全决策点**：路径审批与工具权限合并到 `runtime::approval::evaluate` 一处，`check` 接收参数做路径判定；明确 trust boundary 文档。
3. **清理 P9/P10 堆积**：删除或 feature-gate 无调用方的 version/trace/health/pipeline（后端）/testing；health 改探针协议后再接线。
4. **Verification / Evidence Gate**：以事件旁路观察者实现，复用 `checks.rs`，在 TurnYielded 前后给出证据卡。
5. **Repository Intelligence**：`crates/repo-map`（07 A8）作为 Native HostTool 暴露。
6. **Context Compiler & Memory**：基于 session_index + SQLite FTS，带注入预算（07 B11–B15）。
7. **Durable Execution**：回放缓冲落盘 + 后台任务队列（research/18）。
8. **Model Router**（research/19）与 **Evaluation**（以 runtime-synthetic 剧本 + 追踪库为数据源）。
9. Browser（CDP）与 Computer Use 观察-动作循环最后做，前提是第 1–2 步的权限与审批已统一。
