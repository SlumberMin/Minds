# Intelligence Infrastructure 路线图

**状态：** Phase 1–6 全部已实施（2026-12-12）  
**日期：** 2026-12-12  
**来源：** 用户提供的 Intelligence Infrastructure 规格文档

---

## 一、规格文档核心诉求

三大问题：

1. **Context Efficiency** — 模型只获得当前任务需要的上下文
2. **Tool Reliability** — 减少工具调用全链路错误
3. **Continuous Evaluation** — 采集执行数据，持续改善 Agent

六个 Phase：

- Phase 0: Research & Audit（已完成大部分）
- Phase 1: Observability Foundation
- Phase 2: Context Compiler
- Phase 3: Tool Validation
- Phase 4: Recovery Engine
- Phase 5: Reliability Dashboard
- Phase 6: Benchmark & Optimization

## 二、Minds 现有基础对照

| 规格要求                 | Minds 现状                                   | 差距                                             |
| ------------------------ | -------------------------------------------- | ------------------------------------------------ |
| 五层上下文模型（L0-L4）  | `crates/context-compiler` 已有 L0/L1/L2 组装 | 缺 L3 Task Context 动态生成、L4 Recovery Context |
| Token Budget Manager     | OMP 返回 token usage，宿主有粗略统计         | 缺按模块拆分、缺预算分配、缺自动压缩             |
| Prompt Cache Awareness   | 未实现                                       | 需设计稳定前缀策略                               |
| 工具调用 10 阶段生命周期 | `crates/agent-trace` 有 span 记录            | 缺 Intent/Discovery/Selection 阶段、缺错误分类   |
| 10 类错误分类（A-J）     | trace 有基本 error 字段                      | 缺结构化分类枚举                                 |
| Tool Schema Validator    | 未实现                                       | 需新建 crate                                     |
| Recovery Engine          | 审批系统有部分重试逻辑                       | 缺独立恢复引擎                                   |
| Execution Trace          | `crates/agent-trace` + `trace_observer.rs`   | 已有基础，需扩展错误分类和脱敏                   |
| Reliability Benchmark    | `eval/` 有基础 runner                        | 缺标准化测试集和指标                             |
| A/B Testing              | 未实现                                       | 需设计实验框架                                   |
| Intelligence Dashboard   | `features/trace/` 有基础界面                 | 缺 Overview/Context/Tool Reliability 面板        |

## 三、分阶段实施计划

### Phase 1 — Observability Foundation（补强）

**目标：** 扩展 trace 的错误分类和可观测性

| 任务         | 文件                                 | 说明                                           |
| ------------ | ------------------------------------ | ---------------------------------------------- |
| 错误分类枚举 | `crates/agent-trace/src/error.rs`    | 新增 10 类错误枚举（A-J）                      |
| Trace 扩展   | `crates/agent-trace/src/lib.rs`      | Span 增加 error_category、recovery_action 字段 |
| 脱敏测试     | `crates/agent-trace/src/sanitize.rs` | 确保 API key / token 不进入日志                |

**预计工作量：** 1-2 天

### Phase 2 — Context Compiler（补强）

**目标：** 补全 L3 Task Context 和 Token Budget

| 任务              | 文件                                          | 说明                       |
| ----------------- | --------------------------------------------- | -------------------------- |
| Task Context 生成 | `crates/context-compiler/src/task_context.rs` | 从会话历史提取当前任务信息 |
| Token Budget      | `crates/context-compiler/src/budget.rs`       | 按模块分配 token 预算      |
| 自动压缩          | `crates/context-compiler/src/compress.rs`     | 低价值历史压缩策略         |
| Cache Awareness   | `crates/context-compiler/src/cache.rs`        | 稳定前缀 + 缓存命中统计    |

**预计工作量：** 3-5 天

### Phase 3 — Tool Schema Validator（新建）

**目标：** 工具执行前参数校验

| 任务         | 文件                                 | 说明                       |
| ------------ | ------------------------------------ | -------------------------- |
| 新建 crate   | `crates/schema-validator/`           | JSON Schema 验证           |
| 验证逻辑     | `crates/schema-validator/src/lib.rs` | 必填、类型、枚举、格式检查 |
| 接入工具系统 | `crates/tool-system/src/executor.rs` | 执行前调用验证             |
| 错误反馈     | `crates/tool-system/src/result.rs`   | 结构化验证错误返回给模型   |

**预计工作量：** 2-3 天

### Phase 4 — Recovery Engine（新建）

**目标：** 智能错误恢复

| 任务         | 文件                                 | 说明                               |
| ------------ | ------------------------------------ | ---------------------------------- |
| 新建 crate   | `crates/recovery/`                   | 恢复策略引擎                       |
| 策略实现     | `crates/recovery/src/strategies.rs`  | 参数修复、环境修复、权限修复、重试 |
| 防无限重试   | `crates/recovery/src/limits.rs`      | 最大重试、错误指纹、幂等检查       |
| 接入工具系统 | `crates/tool-system/src/executor.rs` | 失败后触发恢复                     |

**预计工作量：** 3-4 天

### Phase 5 — Reliability Dashboard（UI）

**目标：** 可视化执行数据

| 任务             | 文件                                         | 说明                               |
| ---------------- | -------------------------------------------- | ---------------------------------- |
| Overview 面板    | `features/dashboard/ui/overview.tsx`         | 任务完成率、工具成功率、Token/Task |
| Context 面板     | `features/dashboard/ui/context.tsx`          | 上下文组成、Token 预算、缓存命中   |
| Tool Reliability | `features/dashboard/ui/tool-reliability.tsx` | 工具成功率排行、错误分类           |
| Trace 时间线     | `features/trace/ui/timeline.tsx`             | 扩展现有 trace 界面                |

**预计工作量：** 4-5 天

### Phase 6 — Benchmark & Optimization

**目标：** 评测数据集和 A/B 实验

| 任务       | 文件                     | 说明                   |
| ---------- | ------------------------ | ---------------------- |
| 测试集定义 | `eval/tasks/`            | 标准化工具调用测试场景 |
| 指标统计   | `eval/src/metrics.rs`    | 12 项核心指标计算      |
| A/B 框架   | `eval/src/experiment.rs` | 对照实验支持           |

**预计工作量：** 3-4 天

## 四、架构原则遵守

1. 新 crate 放 `crates/`，不依赖 `tauri`
2. Trace 扩展复用现有 `minds-agent-trace` 数据模型
3. Context Compiler 扩展复用现有 `minds-context-compiler`
4. UI 遵守 400 行上限和分层约束
5. 不重复实现 OMP 已有能力

## 五、风险和约束

| 风险               | 缓解                                    |
| ------------------ | --------------------------------------- |
| Token 估算精度     | 优先用供应商返回的 usage，其次 tiktoken |
| OMP 不支持某些能力 | 明确标注限制，不伪造支持                |
| 恢复引擎引入副作用 | 幂等检查 + 用户确认 + 最大重试限制      |
| A/B 测试样本量不足 | 报告置信区间，不只看平均值              |

## 六、总工作量估计

| Phase    | 天数         |
| -------- | ------------ |
| Phase 1  | 1-2          |
| Phase 2  | 3-5          |
| Phase 3  | 2-3          |
| Phase 4  | 3-4          |
| Phase 5  | 4-5          |
| Phase 6  | 3-4          |
| **合计** | **16-23 天** |

建议按 Phase 顺序逐步推进，每个 Phase 完成后提交推送再进入下一个。

## 七、Phase 1 实施记录（2026-12-12）

- 新增 `crates/agent-trace/src/error.rs`：`ErrorCategory`（A–J 十类，字母码存库、中文标签供界面）、`RecoveryAction`（无/重试/修正参数/修环境/批准后执行/转交用户）、`ErrorEvidence` + `classify()` 纯函数。分类只认明确证据（错误文本子串、机器码、退出码），认不出落 `Unknown`，不臆测。
- `SpanError` 新增 `category` 与 `recovery_action`（旧 `kind` 文本字段保留兼容）；`Span` 同步镜像两字段供直查。
- 新增 `crates/agent-trace/src/sanitize.rs`：按字段名（api_key/token/secret/password/authorization/cookie…）整值替换 + 文本内 Bearer、`name=value` 赋值与已知令牌前缀（sk-/ghp_/github_pat_/xoxb-/AKIA）掩码。`make_content` 为唯一入口统一脱敏；`load_spans` 出库时再脱敏一次（旧行不外泄）。
- SQLite v1→v2：`spans` 增加 `error_category`、`recovery_action` 两列与分类索引，旧库自动迁移。
- 接入：宿主 `trace_observer` 把运行时错误文本与退出码作为证据；工具执行器把 `ToolError` 变体映射为证据（code + message）记录。
- 前端：`bridge/trace.ts` 镜像新类型；Span 详情面板在错误区展示「分类 A–J」与「恢复动作」（无值不渲染）。
- 未做：Intent/Discovery/Selection 阶段 span（属生命周期扩展，留待 Phase 5 仪表盘时一并设计）；恢复引擎本身（Phase 4）——本阶段仅记录恢复动作字段，写入方将来由恢复引擎填充。

## 八、Phase 2 实施记录（2026-12-12）

- 新增 `crates/context-compiler/src/budget.rs`：`ModuleBudget`（权重/下限/上限）+ `allocate()` 注水分配——下限先行、余量按权重分配、天花板截断后余量再分配；总授予永不超总预算，零权重模块只拿下限，小预算时下限等比缩放。`default_modules()` 即原宿主硬编码比例（repo-map 45 / 项目记忆 40 / 全局记忆 15）的命名版。
- `compile` 接入模块预算：`Layer` 新增 `module` 绑定与 `Layer::in_module()`；`CompileRequest.modules` 存在时层上限与模块授予取交集，宿主 `context_inject` 已切换到该策略（800 token 总预算不变）。
- 新增 `compress.rs`：`HistoryEntry`（可钉住）+ `compress_to_budget`——先把最旧的未钉条目压成首行摘要，再压成 id 存根，钉住条目不动；报告含前后 token 与压缩条数。纯函数库，未接入宿主（OMP 自有历史压缩，宿主不叠加第二道）。
- 新增 `cache.rs`：`PrefixSection` 规范顺序（系统指令 < 任务契约 < 工作区事实 < 逐轮上下文）+ `order_sections`、稳定前缀提取/比对、`CacheTracker` 稳定前缀命中率。诚实约束：只证明字节一致，不冒充供应商实际缓存命中（那只能由 generation span 的 cache_read_tokens 证明）。L3 任务上下文仍由 intelligence-policy 的契约承担，未重复造。

## 九、Phase 3 实施记录（2026-12-12）

- 既有 `validate.rs` 已用 jsonschema 做 2020-12 校验，按「不重写成熟逻辑」不另起炉灶：把实现抽为新 crate `crates/schema-validator`（`minds-schema-validator`），tool-system 改为依赖它，`validate.rs` 保留为再导出 shim（集成测试路径不变），网关仍在执行前校验。
- 错误由字符串升级为结构化 `ValidationIssue { path, message }`（实例路径如 `/items/1`）；JSON Schema 本身非法时返回单条根错误而非 panic。网关边界把结构化问题格式化回模型可读文本（`invalid_args`）， omp_bridge 输出不变。
- 新增单测覆盖：必填缺失、类型错误路径、枚举与数值边界、嵌套数组路径、非法 schema。

## 十、Phase 4 实施记录（2026-12-12）

- 新建 `crates/recovery`（`minds-recovery`）：纯决策引擎，不执行任何动作。`fingerprint()` 以分类 + 归一化消息（小写、空白折叠、数字串归一为 `#`）聚合同一失败；`RecoveryEngine` 按指纹在 120s 窗口内计数，默认上限 3 次尝试，超限升级。
- 决策规则：瞬态类（超时/依赖不可用/模型服务失败/执行失败）仅当工具声明 `idempotent_hint` 才建议重试，否则升级（可能已产生副作用）；参数无效→建议修正参数，环境缺失→建议修环境，权限拒绝→建议批准后执行，其余升级。理由为一行中文可直接呈现给用户。
- 接入工具网关：执行失败（错误结果或 ToolError）先分类再咨询引擎，建议 Retry 且未超限才以原参数重发；参数不改动、不绕过权限（校验与审批仍在执行前一次性通过）。新增网关级测试：幂等工具首次超时后重试成功（调用 2 次）、非幂等工具只调用 1 次。
- 未做：自动修正参数、自动修环境——引擎只给出建议动作，由调用方/用户执行，避免无人值守地改参数与环境。

## 十一、Phase 5 实施记录（2026-12-12）

- 宿主新增聚合查询 `storage::reliability_summary()` 与命令 `trace_reliability`：轮次/失败轮次、span 总数与错误数、按错误分类（A–J 字母码）计数、按工具调用/失败计数、生成 token 三项汇总（输入/输出/缓存读取，取自 span attributes，坏数据按 0 计）。无数据库文件时返回全零摘要。
- 前端在追踪视图内增加「追踪 / 可靠性」模式切换（`features/trace/ui/reliability-view.tsx` + `reliability.css`），未新增顶级导航：概览四瓷砖、工具可靠性表、错误分类列表、上下文与缓存说明；空状态、加载态、错误态齐全，样式只用 token 与刻度字号。
- Web 预览已实测：外壳与切换条渲染正常，无宿主桥时面板显示空状态文案，不报错。
- 未做：按会话/时间窗过滤的聚合（当前为全库汇总）；上下文组成面板（逐层 ledger 未落库，面板只报可证明的 token 与缓存计数）。

## 十二、Phase 6 实施记录（2026-12-12）

- 新增 `eval/src/metrics.rs`：通过率、按任务种类的通过率、耗时均值/中位/p95（最近秩法）；运行结束自动打印总览与分种类摘要，`TaskResult` 新增 `kind` 字段（旧 results.json 缺该字段时按空串兼容读取）。
- 新增 `eval/src/experiment.rs`：两臂通过率的 Wilson 95% 区间 + 两比例 z 检验（p<0.05 判显著），样本不足 30/臂时结论标注「仅供参考」——评测规模小，点估计会骗人，区间不骗人。
- 运行器新增 `--compare BASELINE.json CANDIDATE.json`：读取两份历史结果、输出两臂通过数、区间、差值（百分点）、z、p 与裁决。已用合成文件冒烟：20/40 → 34/40 判「显著优于（p=0.001）」。
- 诚实边界：运行器本身仍是判定桩（OMP RPC 执行接入仍为既有 TODO，未在本阶段伪造）；本阶段交付的是对真实运行结果（无论来自当前运行器还是将来接入的执行器）都可用的统计与对比层。
