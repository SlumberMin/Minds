# 23 · 分阶段开发 Roadmap 与验收标准

> 2026-12-10 · 综合 Phase 0 全面审计报告、Phase 1 技术对照表、以及本批三份设计文档（Permission Sandbox / Performance / 本文），制定可执行的阶段化开发路线图。
> 依赖关系：Phase A → B → C → D → E → F，Phase G 贯穿全程。

---

## 0. 总览

```
Phase A          Phase B          Phase C          Phase D
基础设施    →    可视化与交互  →   后台任务    →    能力管理
(4-6 wk)         (4-6 wk)         (4-6 wk)         (3-4 wk)
                                                      │
Phase E          Phase F          Phase G            │
智能路由    ←    上下文编译    ←── 设计打磨(ongoing) ←┘
(3-4 wk)         (4-6 wk)         (持续)
```

| Phase | 名称         | 时长   | 前置           | 核心产出                                        |
| ----- | ------------ | ------ | -------------- | ----------------------------------------------- |
| A     | 基础设施     | 4-6 周 | 无（当前状态） | Agent Trace + 执行状态 + MCP 安全               |
| B     | 可视化与交互 | 4-6 周 | A              | Trace UI + 虚拟化 + 分支 + Parts 模型           |
| C     | 后台任务     | 4-6 周 | A              | Task/Run/Step + Pause/Resume + Task Center      |
| D     | 能力管理     | 3-4 周 | A, B           | Capability Registry + Permission 增强 + 统一 UI |
| E     | 智能路由     | 3-4 周 | D              | Model Router + Budget + Fallback                |
| F     | 上下文编译   | 4-6 周 | B, D           | Repo Map + Context Compiler + Memory            |
| G     | 设计打磨     | 持续   | 所有 Phase     | 响应式 + Liquid Glass + 设计系统                |

---

## Phase A：基础设施（4-6 周）

### 目标

建立 Agent Trace、执行状态机和 MCP 安全基线。这是所有后续功能的前提。

### 任务清单

| #   | 任务                                 | 产出                                                                                | 依赖   | 工作量 | 来源                                                                                                                               |
| --- | ------------------------------------ | ----------------------------------------------------------------------------------- | ------ | ------ | ---------------------------------------------------------------------------------------------------------------------------------- |
| A1  | Agent Trace 数据模型（Rust）         | `crates/agent-trace/`：Trace / Span / SpanKind / SpanAttributes 类型定义 + 单元测试 | 无     | 中     | [21-permission-sandbox-design.md](21-permission-sandbox-design.md) §5, [13-agent-trace-research.md](13-agent-trace-research.md) §4 |
| A2  | Agent Trace SQLite 存储              | `crates/agent-trace/`：traces / spans / span_content 三表 + CRUD + 迁移             | A1     | 中     | [13-agent-trace-research.md](13-agent-trace-research.md) §4                                                                        |
| A3  | OMP translate 层埋点                 | `crates/runtime-omp/src/translate.rs`：每个 turn/tool/model 调用自动产出 Span       | A1, A2 | 高     | [15-phase1-Technology-comparison.md](15-phase1-technology-comparison.md) §2 缺口1                                                  |
| A4  | TraceRecorder 集成                   | 宿主层：RuntimeEvent 流 → TraceRecorder → SQLite（旁路，不影响现有对话流）          | A2, A3 | 中     | 新                                                                                                                                 |
| A5  | 执行状态枚举（Rust）                 | `crates/runtime/src/domain.rs`：11 态 ExecutionState enum + 状态转换规则 + 测试     | 无     | 低     | [15-phase1-technology-comparison.md](15-phase1-technology-comparison.md) §2 缺口2                                                  |
| A6  | MCP 安全增强：available_tools 白名单 | `crates/runtime-omp/`：限制暴露给 OMP 的工具集                                      | 无     | 低     | [15-phase1-technology-comparison.md](15-phase1-technology-comparison.md) §2 缺口4                                                  |
| A7  | MCP 安全增强：环境变量黑名单         | `crates/runtime-omp/`：阻止 secret 泄露                                             | 无     | 低     | 同上                                                                                                                               |
| A8  | 性能测量基础设施                     | `apps/desktop/src/lib/performance-monitor.ts` + Rust tracing 埋点                   | 无     | 低     | [22-performance-optimization.md](22-performance-optimization.md) §2                                                                |
| A9  | 权限审计旁路                         | `crates/runtime/src/approval.rs`：在现有审批流程中插入审计日志记录（只记录不干预）  | A2     | 低     | [21-permission-sandbox-design.md](21-permission-sandbox-design.md) §4                                                              |
| A10 | 前端 conversation store 隔离         | `features/conversation/model/`：按 sessionId 隔离 Zustand store                     | 无     | 低     | [15-phase1-technology-comparison.md](15-phase1-technology-comparison.md) §2 缺口2                                                  |

### 依赖关系

```
A1 ──→ A2 ──→ A3 ──→ A4
              │
A9 ←──────────┘

A5（独立）
A6, A7（独立）
A8（独立）
A10（独立）
```

### 验收标准

| 标准                 | 验证方法                            | 通过条件                                                            |
| -------------------- | ----------------------------------- | ------------------------------------------------------------------- |
| Trace 记录端到端     | 启动应用，执行一轮对话，检查 SQLite | traces 表有记录，spans 表有 Generation / Tool / Agent 三种 SpanKind |
| OMP 事件全覆盖       | 审查 translate.rs 的事件处理分支    | 每个 OMP 事件类型至少产出一种 Span                                  |
| 执行状态机编译期保证 | Rust 类型测试                       | 非法状态转换无法编译                                                |
| MCP 白名单生效       | 配置白名单后检查 OMP 可见工具       | 不在白名单中的工具不出现在 `available_tools`                        |
| 性能基线数据         | 运行测量基础设施                    | 有启动时间、消息渲染时间、reducer 耗时的基线记录                    |
| `check:all` 全绿     | CI                                  | 所有现有测试 + 新增测试通过                                         |

### 风险

| 风险                         | 概率 | 影响 | 缓解                                          |
| ---------------------------- | ---- | ---- | --------------------------------------------- |
| OMP translate 层埋点侵入性大 | 中   | 高   | 使用装饰器模式，不修改现有 translate 函数签名 |
| SQLite 并发写入冲突          | 低   | 中   | 使用 WAL 模式 + 写入队列                      |
| 性能测量影响实际性能         | 低   | 低   | 生产构建中完全移除                            |

---

## Phase B：可视化与交互（4-6 周）

### 目标

Trace 瀑布时间线 UI、消息列表虚拟化、消息分支、Parts-based 消息模型。解决最大的用户体验和性能问题。

### 任务清单

| #   | 任务                       | 产出                                                                                      | 依赖 | 工作量 | 来源                                                                                                                                 |
| --- | -------------------------- | ----------------------------------------------------------------------------------------- | ---- | ------ | ------------------------------------------------------------------------------------------------------------------------------------ |
| B1  | Trace 列表 UI              | `features/trace/`：按时间排序，按 session 分组，显示标题/时长/状态/token 摘要             | A4   | 中     | [13-agent-trace-research.md](13-agent-trace-research.md) §4                                                                          |
| B2  | 瀑布时间线 UI              | `features/trace/`：水平条形图，按 parent_id 嵌套，按 SpanKind 着色                        | B1   | 高     | [13-agent-trace-research.md](13-agent-trace-research.md) §4                                                                          |
| B3  | Span 详情面板              | `features/trace/`：名称/kind/时长/input/output/attributes/events/error                    | B1   | 中     | 同上                                                                                                                                 |
| B4  | 消息列表虚拟化             | `features/conversation/`：行级虚拟化（@tanstack/react-virtual），行选择器，padding spacer | A8   | 高     | [14-assistant-ui-research.md](14-assistant-ui-research.md) §3, [22-performance-optimization.md](22-performance-optimization.md) §3.1 |
| B5  | 消息分支树模型             | `features/conversation/model/`：parentId 分支 + BranchPicker                              | 无   | 中     | [14-assistant-ui-research.md](14-assistant-ui-research.md) §3                                                                        |
| B6  | Parts-based 消息结构       | `features/conversation/model/`：消息内容从扁平文本演进为 Parts 数组                       | B5   | 中     | [14-assistant-ui-research.md](14-assistant-ui-research.md) §2                                                                        |
| B7  | 工具调用状态生命周期       | `features/conversation/ui/`：running → requires-action → complete                         | B6   | 低     | [14-assistant-ui-research.md](14-assistant-ui-research.md) §3                                                                        |
| B8  | "留收据" UX                | `features/conversation/ui/interactions/`：审批决策后显示决策记录                          | B7   | 低     | [14-assistant-ui-research.md](14-assistant-ui-research.md) §3                                                                        |
| B9  | `content-visibility: auto` | 全局 CSS：屏外消息跳过绘制                                                                | B4   | 低     | [22-performance-optimization.md](22-performance-optimization.md) §3.5                                                                |
| B10 | 启动时间优化               | `apps/desktop/`：关键路径分析 + 延迟加载非关键面板                                        | A8   | 中     | [22-performance-optimization.md](22-performance-optimization.md) §3.4                                                                |

### 依赖关系

```
A4 ──→ B1 ──→ B2
              │
              └──→ B3

B4 ──→ B9
A8 ──→ B4, B10

B5 ──→ B6 ──→ B7 ──→ B8
```

### 验收标准

| 标准                   | 验证方法                       | 通过条件                                          |
| ---------------------- | ------------------------------ | ------------------------------------------------- |
| 1000+ 消息对话流畅渲染 | 生成 1000 条消息测试对话，滚动 | 帧率 ≥ 55fps，无可见卡顿                          |
| Trace 瀑布时间线可用   | 执行对话后查看 Trace 面板      | 能看到完整的 Span 树，按时间排列，可折叠          |
| 消息分支可用           | 编辑消息后检查分支             | 编辑创建新分支，旧内容不丢失，BranchPicker 可切换 |
| Parts 模型正确渲染     | 发送含工具调用的对话           | reasoning / tool-call / text 分别渲染             |
| 会话切换 ≤ 150ms       | 性能测量                       | 1000 条消息的会话切换 ≤ 150ms                     |
| `check:all` 全绿       | CI                             | 所有测试通过                                      |

### 风险

| 风险                            | 概率 | 影响 | 缓解                                                  |
| ------------------------------- | ---- | ---- | ----------------------------------------------------- |
| 虚拟化与流式消息高度变化冲突    | 中   | 高   | 流式行使用 `content-visibility: auto` + 节流高度更新  |
| Parts 模型与现有 reducer 不兼容 | 中   | 高   | 渐进演进：现有 reducer 不动，UI 层增加 Parts 视图     |
| 消息分支需要 OMP 协议支持       | 中   | 高   | 先在前端实现分支模型，OMP 侧用 navigate_tree 已有能力 |
| Trace UI 复杂度高               | 中   | 中   | 先实现最小版本（列表 + 简单时间线），瀑布图可迭代     |

---

## Phase C：后台任务（4-6 周）

### 目标

实现 Task/Run/Step 数据模型、Pause/Resume/Cancel、Task Center UI、应用关闭时的持久化。

### 任务清单

| #   | 任务                           | 产出                                                                        | 依赖   | 工作量 | 来源                                                                        |
| --- | ------------------------------ | --------------------------------------------------------------------------- | ------ | ------ | --------------------------------------------------------------------------- |
| C1  | Task/Run/Step 数据模型（Rust） | `crates/task/`：Task（用户请求）→ Run（一次执行尝试）→ Step（原子操作）层级 | A5     | 中     | [15-phase1-technology-comparison.md](15-phase1-technology-comparison.md) §2 |
| C2  | Task SQLite 存储               | `crates/task/`：tasks / runs / steps 三表 + CRUD                            | C1     | 中     | 新                                                                          |
| C3  | Task 生命周期管理              | `crates/task/`：创建 / 启动 / 暂停 / 恢复 / 取消 / 完成                     | C1, C2 | 高     | 新                                                                          |
| C4  | Pause/Resume API               | `crates/runtime/`：RuntimeAdapter trait 扩展 pause/resume 方法              | C3, A5 | 中     | [15-phase1-technology-comparison.md](15-phase1-technology-comparison.md) §2 |
| C5  | 应用关闭持久化                 | `crates/task/`：应用关闭时保存活跃 Task 状态，启动时恢复                    | C2, C3 | 中     | 新                                                                          |
| C6  | Task Center UI                 | `features/task/`：任务列表、状态、操作（暂停/恢复/取消）                    | C3     | 高     | 新                                                                          |
| C7  | Task 与 Trace 集成             | `crates/task/`：每个 Run 自动关联 Trace                                     | C2, A4 | 低     | 新                                                                          |
| C8  | 后台执行（窗口最小化时）       | `apps/desktop/src-tauri/`：窗口最小化时保持 Task 执行                       | C3     | 中     | 新                                                                          |

### 依赖关系

```
A5 ──→ C1 ──→ C2 ──→ C3 ──→ C4
              │              │
              │              ├──→ C5
              │              ├──→ C6
              │              └──→ C8
              │
A4 ──────────→ C7
```

### 验收标准

| 标准                | 验证方法                       | 通过条件                                  |
| ------------------- | ------------------------------ | ----------------------------------------- |
| Task 端到端执行     | 创建 Task，观察执行完成        | Task 状态从 Pending → Running → Completed |
| Pause/Resume        | 暂停正在执行的 Task，恢复      | 暂停后状态为 Paused，恢复后继续执行       |
| 应用重启恢复        | 执行 Task 时关闭应用，重新打开 | Task 状态恢复，可继续执行或查看结果       |
| Task Center UI 可用 | 打开 Task Center               | 能看到所有 Task 的状态、操作按钮可用      |
| 后台执行            | 最小化窗口，等待 Task 完成     | Task 在后台完成，恢复窗口后可看到结果     |
| `check:all` 全绿    | CI                             | 所有测试通过                              |

### 风险

| 风险                    | 概率 | 影响 | 缓解                                                                  |
| ----------------------- | ---- | ---- | --------------------------------------------------------------------- |
| OMP 不支持 pause/resume | 高   | 高   | 在宿主层模拟暂停（停止发送 prompt，缓存中间状态）                     |
| 应用关闭时状态不一致    | 中   | 高   | 使用 WAL + 事务保证原子写入                                           |
| 后台执行被 OS 限制      | 中   | 中   | Tauri 的 `backgroundThrottling` 配置；Windows 用 `SetProcessPriority` |
| Task 模型过度设计       | 中   | 中   | 先实现最小版本（Task → Step 两级），Run 在需要时再加                  |

---

## Phase D：能力管理（3-4 周）

### 目标

Capability Registry 统一注册表、权限增强（细粒度维度 + Allowance + 审计）、统一管理 UI。

### 任务清单

| #   | 任务                         | 产出                                                                                          | 依赖 | 工作量 | 来源                                                                    |
| --- | ---------------------------- | --------------------------------------------------------------------------------------------- | ---- | ------ | ----------------------------------------------------------------------- |
| D1  | Capability Registry 数据模型 | `crates/runtime/src/capability.rs`：CapabilityManifest / CapabilityEntry / CapabilityRegistry | A9   | 中     | [21-permission-sandbox-design.md](21-permission-sandbox-design.md) §5   |
| D2  | Capability 发现逻辑          | MCP（解析 mcp.json）+ Skill（omp skill list）+ Agent（扫描 *.md）+ BuiltinTool（硬编码）      | D1   | 中     | 同上                                                                    |
| D3  | Permission Engine 求值逻辑   | `crates/runtime/src/permission.rs`：PermissionDimension / AllowanceScope / evaluate()         | A9   | 中     | [21-permission-sandbox-design.md](21-permission-sandbox-design.md) §2-3 |
| D4  | Allowance CRUD               | Rust 命令 + bridge 封装                                                                       | D3   | 中     | 同上 §6                                                                 |
| D5  | 权限管理 UI                  | `features/settings/ui/permissions-panel.tsx`：维度概览 + Allowance 列表 + 审计日志            | D4   | 中     | 同上 §7                                                                 |
| D6  | Capability 面板 UI           | `features/settings/ui/capabilities-panel.tsx`：统一能力视图                                   | D2   | 中     | 同上 §7                                                                 |
| D7  | 审批卡片 scope 选择          | `features/conversation/ui/interactions/`：批准时选择 Allowance scope                          | D4   | 低     | 同上 §7                                                                 |
| D8  | 审计日志导出 + 自动清理      | JSONL 导出 + 可配置保留策略                                                                   | D3   | 低     | 同上 §4                                                                 |

### 依赖关系

```
A9 ──→ D1 ──→ D2 ──→ D6
 │
 └──→ D3 ──→ D4 ──→ D5
              │
              ├──→ D7
              └──→ D8
```

### 验收标准

| 标准             | 验证方法                                       | 通过条件                                          |
| ---------------- | ---------------------------------------------- | ------------------------------------------------- |
| 所有能力可见     | 打开 Capability 面板                           | MCP / Skill / Agent / Hook / BuiltinTool 全部列出 |
| 细粒度权限生效   | 为"命令执行"维度设置 Allow-Global（bun run *） | 匹配的 bun run 命令不再弹出审批                   |
| 审计记录完整     | 执行含审批的对话后查看审计日志                 | 每次权限决策都有记录（时间、维度、结果、原因）    |
| Allowance 可撤销 | 撤销一条 Allowance 后执行匹配操作              | 操作重新触发审批                                  |
| `check:all` 全绿 | CI                                             | 所有测试通过                                      |

### 风险

| 风险                                | 概率 | 影响 | 缓解                                                    |
| ----------------------------------- | ---- | ---- | ------------------------------------------------------- |
| 权限维度太多导致用户困惑            | 中   | 高   | 默认只显示 3 个维度（文件读/写/命令执行），其余在"高级" |
| Capability 发现逻辑与现有设置页重复 | 高   | 中   | 渐进迁移：Registry 先作为只读缓存，现有面板仍为权威源   |
| Allowance 优先级冲突                | 低   | 中   | 优先级硬编码：Deny > Global > Project > Session > Ask   |

---

## Phase E：智能路由（3-4 周）

### 目标

Model Router 自动选择模型、Budget 成本控制、Fallback 故障转移。

### 任务清单

| #   | 任务                  | 产出                                                               | 依赖   | 工作量 | 来源 |
| --- | --------------------- | ------------------------------------------------------------------ | ------ | ------ | ---- |
| E1  | Model Router 数据模型 | `crates/router/`：RoutingRule / BudgetConfig / FallbackChain       | D1     | 中     | 新   |
| E2  | 路由策略引擎          | `crates/router/`：按任务类型 / 复杂度 / 成本选择模型               | E1     | 中     | 新   |
| E3  | Budget 控制           | `crates/router/`：每次对话 / 每日 / 每月的 token 预算 + 成本追踪   | E1     | 中     | 新   |
| E4  | Fallback 链           | `crates/router/`：主模型失败时自动切换到备用模型                   | E1     | 低     | 新   |
| E5  | 路由 UI               | `features/settings/ui/router-panel.tsx`：路由规则配置 + 成本仪表盘 | E2, E3 | 中     | 新   |
| E6  | 与 Trace 集成         | 每次模型选择记录在 Trace 中（Generation Span 已有 model 属性）     | E2, A4 | 低     | 新   |

### 依赖关系

```
D1 ──→ E1 ──→ E2 ──→ E5
       │
       ├──→ E3 ──→ E5
       └──→ E4

A4 ──→ E6
```

### 验收标准

| 标准             | 验证方法                              | 通过条件                                       |
| ---------------- | ------------------------------------- | ---------------------------------------------- |
| 自动模型选择     | 配置路由规则，执行对话                | 简单问题路由到轻量模型，复杂问题路由到强力模型 |
| Budget 控制生效  | 设置日预算，执行对话直到超限          | 超限时提示用户，不再自动发送请求               |
| Fallback 工作    | 配置主模型 + 备用模型，模拟主模型失败 | 自动切换到备用模型，用户看到降级提示           |
| 成本追踪准确     | 执行对话后查看成本                    | 与 Provider 账单误差 ≤ 5%                      |
| `check:all` 全绿 | CI                                    | 所有测试通过                                   |

### 风险

| 风险                            | 概率 | 影响 | 缓解                                                    |
| ------------------------------- | ---- | ---- | ------------------------------------------------------- |
| 路由决策增加延迟                | 中   | 中   | 路由求值是纯计算（< 1ms），不引入网络请求               |
| 成本估算不准确                  | 中   | 中   | 使用 Provider 官方定价数据（从 catalog 获取），定期更新 |
| Fallback 循环（备用模型也失败） | 低   | 高   | 最多尝试 3 个模型，然后报错                             |
| 与 OMP 的模型切换冲突           | 中   | 高   | 路由在宿主层决策，通过 OMP 的 model switch 命令生效     |

---

## Phase F：上下文编译（4-6 周）

### 目标

Repo Map（tree-sitter 代码索引）、Context Compiler 管线、Memory 系统。

### 任务清单

| #   | 任务                  | 产出                                                                     | 依赖   | 工作量 | 来源                                                                    |
| --- | --------------------- | ------------------------------------------------------------------------ | ------ | ------ | ----------------------------------------------------------------------- |
| F1  | tree-sitter 代码索引  | `crates/code-index/`：文件 → AST → 符号表（函数/类/导入）                | 无     | 高     | [10-phase0-comprehensive-audit.md](10-phase0-comprehensive-audit.md) §8 |
| F2  | Repo Map 生成         | `crates/code-index/`：符号表 → 结构化仓库地图（目录树 + 符号摘要）       | F1     | 中     | 新                                                                      |
| F3  | Context Compiler 管线 | `crates/context/`：请求 → 相关性评分 → 选择文件 → 截断/压缩 → 组装上下文 | F2     | 高     | 新                                                                      |
| F4  | 上下文压缩            | `crates/context/`：大文件摘要 / 代码块选择 / 无关内容裁剪                | F3     | 中     | 新                                                                      |
| F5  | Memory 系统数据模型   | `crates/memory/`：短期记忆（会话内）+ 长期记忆（跨会话）                 | A2     | 中     | 新                                                                      |
| F6  | Memory 写入           | `crates/memory/`：对话结束时提取关键信息存入长期记忆                     | F5     | 中     | 新                                                                      |
| F7  | Memory 检索           | `crates/memory/`：新对话开始时检索相关记忆注入上下文                     | F5, F3 | 中     | 新                                                                      |
| F8  | Context UI            | `features/context/`：当前上下文概览（哪些文件被选中、为什么、成本）      | F3     | 中     | 新                                                                      |

### 依赖关系

```
F1 ──→ F2 ──→ F3 ──→ F4 ──→ F8
              │
A2 ──→ F5 ──→ F6
       │
       └──→ F7 ←── F3
```

### 验收标准

| 标准             | 验证方法                       | 通过条件                                  |
| ---------------- | ------------------------------ | ----------------------------------------- |
| Repo Map 生成    | 对 Minds 自身仓库生成 Repo Map | 包含所有模块、关键函数、导入关系          |
| 上下文自动选择   | 提问"审批系统如何工作"         | 自动选择 approval.rs、ADR-0012 等相关文件 |
| 上下文窗口不超限 | 大仓库中提问                   | 编译后上下文 ≤ 模型 context window        |
| 长期记忆跨会话   | 对话 A 告知偏好，对话 B 验证   | 对话 B 自动应用偏好                       |
| `check:all` 全绿 | CI                             | 所有测试通过                              |

### 风险

| 风险                            | 概率 | 影响 | 缓解                                                            |
| ------------------------------- | ---- | ---- | --------------------------------------------------------------- |
| tree-sitter 解析器覆盖不全      | 中   | 中   | 先支持 Rust + TypeScript（Minds 主要语言），其余用正则 fallback |
| 上下文编译器质量影响 Agent 表现 | 高   | 高   | 提供手动覆盖（用户可 @file 强制包含）                           |
| Memory 提取质量差               | 中   | 中   | 使用 LLM 提取（额外一次模型调用），而非规则                     |
| 索引大仓库慢                    | 中   | 中   | 增量索引（按文件 mtime），首次全量索引后只更新变更文件          |

---

## Phase G：设计打磨（持续）

### 目标

响应式布局（4 断点）、Liquid Glass 精调、设计系统完善。贯穿所有 Phase，不单独占用开发周期。

### 任务清单

| #   | 任务                      | 产出                                                            | 依赖   | 工作量 | 来源                                                                       |
| --- | ------------------------- | --------------------------------------------------------------- | ------ | ------ | -------------------------------------------------------------------------- |
| G1  | 响应式布局：4 断点 CSS    | `packages/ui/` + 各 feature：wide / default / compact / min     | 无     | 中     | [22-performance-optimization.md](22-performance-optimization.md) §5        |
| G2  | 对话视图响应式            | compact 下隐藏工作区面板，min 下侧栏可折叠                      | G1     | 中     | 同上                                                                       |
| G3  | 设置面板响应式            | compact 下全屏显示                                              | G1     | 低     | 同上                                                                       |
| G4  | Liquid Glass 多显示器验证 | 真机测试：混合 DPI / HDR / 多屏                                 | 无     | 中     | [10-phase0-comprehensive-audit.md](10-phase0-comprehensive-audit.md) §2    |
| G5  | 设计系统组件补全          | `packages/ui/`：缺失的基础组件（Popover / Tooltip / Dialog 等） | 无     | 中     | 新                                                                         |
| G6  | 键盘布局验证              | 多语言键盘（CJK / RTL / 组合键）验证                            | G1     | 低     | [10-phase0-comprehensive-audit.md](10-phase0-comprehensive-audit.md) §2 R7 |
| G7  | 最小尺寸 / 溢出验收       | 所有页面在最小窗口下不溢出不截断                                | G1, G2 | 低     | 同上                                                                       |

### 验收标准

| 标准               | 验证方法                  | 通过条件                                  |
| ------------------ | ------------------------- | ----------------------------------------- |
| 4 断点可用         | 在 4 个宽度下检查所有页面 | 不溢出、不截断、可操作                    |
| Glass 多显示器稳定 | 真机测试                  | 无闪烁、无错位、拖动窗口时平滑            |
| 设计系统完整       | 检查 packages/ui 组件清单 | 所有 feature 使用的组件都有对应的基础版本 |
| 键盘布局无异常     | 多语言键盘测试            | CJK 输入法不触发快捷键、RTL 布局不破坏    |

---

## 全局依赖图

```
Phase A (基础设施)
  ├──→ Phase B (可视化与交互)
  │      ├──→ Phase F (上下文编译)
  │      └──→ Phase G (设计打磨)
  ├──→ Phase C (后台任务)
  ├──→ Phase D (能力管理)
  │      ├──→ Phase E (智能路由)
  │      └──→ Phase F (上下文编译)
  └──→ Phase G (设计打磨，贯穿全程)
```

**关键路径：** A → B → F（上下文编译依赖消息虚拟化和 Capability Registry）

**可并行的 Phase：**

- A 完成后，B / C / D 可以部分并行（不同开发者负责不同 Phase）
- G 贯穿全程，每个 Phase 的 UI 工作同步做响应式适配

---

## 里程碑与发布节点

| 里程碑         | 包含 Phase | 预期时间 | 发布意义                             |
| -------------- | ---------- | -------- | ------------------------------------ |
| **M1：可观测** | A          | 第 6 周  | 内部可用：Trace 记录 + 性能基线      |
| **M2：流畅**   | A + B      | 第 12 周 | Alpha 发布：虚拟化 + Trace UI + 分支 |
| **M3：自主**   | A + B + C  | 第 18 周 | Beta 发布：后台任务 + 应用重启恢复   |
| **M4：可控**   | A-D        | 第 22 周 | RC 发布：权限增强 + 能力管理         |
| **M5：智能**   | A-E        | 第 26 周 | 1.0 候选：模型路由 + 成本控制        |
| **M6：完整**   | A-F        | 第 32 周 | 1.0 发布：上下文编译 + 记忆系统      |

---

## 不做的事项

| 事项                             | 原因                                                 |
| -------------------------------- | ---------------------------------------------------- |
| 引入 OTel SDK                    | 桌面应用不需要 collector，仅采用命名约定             |
| 引入 ClickHouse / PostgreSQL     | SQLite 足够，零配置                                  |
| 引入 Temporal / DBOS             | 桌面应用不需要分布式编排                             |
| 完整 Computer Use / 浏览器自动化 | 基础设施（Trace / 后台任务）未就绪前不做             |
| 多 Runtime 并行                  | 第二个 Adapter 的前提是 Trace 和后台任务基础设施就绪 |
| 替换现有对话状态机               | 补充而非替换，Parts 模型渐进演进                     |
| 引入 Electron                    | Tauri 更轻量，已是既定技术栈                         |
| 引入完整 assistant-ui 组件库     | Minds 有自己的设计系统                               |

---

## 团队配置建议

| Phase | 最少人数                  | 技能要求                        |
| ----- | ------------------------- | ------------------------------- |
| A     | 1 Rust + 1 TS             | Rust 数据建模 + TypeScript 前端 |
| B     | 1 Rust + 1 TS（前端专长） | 虚拟化 / 动画 / 性能优化        |
| C     | 1 Rust（核心）+ 1 TS      | 并发 / 持久化 / 状态管理        |
| D     | 1 Rust + 1 TS（UI 专长）  | 权限系统 / 设置面板             |
| E     | 1 Rust                    | 路由算法 / 成本模型             |
| F     | 1 Rust + 1 TS             | tree-sitter / NLP / 上下文工程  |
| G     | 0.5 TS（CSS 专长）        | 响应式 / 设计系统               |

如果只有一人开发，按 Phase 顺序串行推进，预计 32-40 周完成 M6。
