# dsh-workflow-boost 案例：15 个模块与它们吸收的机制

> 对象：用户自研的 DeepSeek Harness 插件 `dsh-workflow-boost` 1.3.2（MIT，`SlumberMin/dsh-workflow-boost`），本地副本在 `D:\Users\Lie\Desktop\插件\`。
>
> 证据等级：**【本机】** = 直接读取本地源码与文档（`README.md`、`ARCHITECTURE.md`、`lib/*.js`、`package.json`）；**【底稿】** = 其 `_research/` 下的三份调研文档。
>
> 这份插件的价值有三层：它自己是一套可借鉴的 Agent 工作流机制；它证明了"插件层能补什么"的边界；它的调研底稿是一份现成的跨 harness 机制清单。

## 1. 插件本身值得学的东西

### 1.1 设计红线（`ARCHITECTURE.md` §0）

这套红线对任何"给别人的 Agent 打补丁"的项目都适用：

| 红线             | 含义                               |
| ---------------- | ---------------------------------- |
| 静态系统提示词段 | 只在会话开始时注册一次，不每步改   |
| 历史尾部追加     | 新信息只追加到对话末尾，不重写前缀 |
| 最旧处替换       | 清理上下文集从最老的位置开始       |
| 阈值触发         | 不做每步都跑的检查                 |
| fail-open        | 插件自身失败不能拖垮宿主           |
| 不重复原生能力   | 先审计宿主已有什么，只补空位       |

这六条本质上是**KV 缓存纪律 + 可靠性纪律**，与 Minds 的 Runtime 适配器原则高度一致（见 [runtime-adapter.md](../../architecture/runtime-adapter.md)）。

### 1.2 工程结构值得抄

- **纯逻辑与宿主解耦**：所有决策/渲染/状态机放 `lib/pure/<name>-core.js`，不 import 任何 `@deepseek-ai/*`；单测可在干净 Node 里跑。
- **宿主能力动态加载**：一律 `loadHost('@deepseek-ai/...')` 动态 import，避免干净环境单测失败。
- **统一模块契约**：每个模块导出 `install(ctx, config, state)`，返回可选的 disposer。
- **配置即 schema**：用宿主真实的 `schemastery`，不是 zod（曾因混用 zod API 导致真实宿主加载失败，见 `_workbuddy` 日志里的复盘）。
- **发布前用真实宿主校验**：`test/verify-config.mjs` 用宿主真实 schemastery 加载配置，避免 fake 把 schema 错误掩盖掉。

> 这五条合起来就是"**插件必须能在真实宿主上加载**"的工程闭环。Minds 的插件体系（Phase 4）应原样采用：纯逻辑可单测 + 真实宿主契约测试 + 发布前校验。

### 1.3 15 个模块（1.3.2）

| 模块             | 借鉴来源                              | 机制                                                                                 |
| ---------------- | ------------------------------------- | ------------------------------------------------------------------------------------ |
| `microcompact`   | ZCode                                 | 全量总结前先清旧工具结果；压力/剩余预算双阈值；保留首条任务上下文与最新 5 组工具结果 |
| `focusChain`     | Cline                                 | 每 N 次工具调用注入活清单快照（含 Next 行/验收标准）；压缩后强制注入                 |
| `duplicateGuard` | OpenHands / OpenCode                  | Stuck Detector 五模式；先提醒（3）后拦截（5）；恢复类工具豁免                        |
| `turnGuard`      | Claude Code Stop hook                 | 回合预算（步数/耗时/token）；有 goal 无证据时 steer 收尾                             |
| `editCheck`      | Aider / SWE-agent                     | 写类工具成功后按 glob 跑配置命令，失败回灌，最多 3 次                                |
| `checkpoint`     | Cline / Gemini / Claude Code          | 写前备份被改文件；`checkpoint_list/diff/restore` 工具                                |
| `goalGate`       | ZCode Goal Mode                       | `goal_verify` 跑多验证命令 + git 证据；enforce 下无证据拦截 complete                 |
| `repoMap`        | Aider                                 | 正则抽定义 + 个性化引用排序 + 增量索引，token 预算内输出                             |
| `cacheReport`    | Claude Code / Manus / ZCode           | expected/unexpected miss 归因、压缩账本、成本估算                                    |
| `memoryLint`     | Claude Code / Cline                   | AGENTS.md/CLAUDE.md 只读审计 + `memory_propose` 提案，绝不自动改                     |
| `hookBus`        | Claude Code hooks                     | 六个事件映射为 allow/deny/addContext/steer，默认关                                   |
| `handoffNotes`   | Anthropic context engineering         | 压缩前把 goal/todo/最近活动写成笔记，压缩后注入一次                                  |
| `skillPack`      | Claude Code / OpenHands skills        | 注册 4 个技能（verify/cache/checkpoint/repomap）                                     |
| `reviewGate`     | OpenHands Critic / Claude Code review | 确定性检查 diff：密钥/冲突标记/调试残留/异常大删除                                   |
| `stylePack`      | 当代 output style                     | 静态身份段 + `/boost-*` 命令，切换只追加尾部 notice                                  |

**明确不做**：重写原生 pruner/compaction、rulesRouter、每步动态工具集、并行子代理编排、pre-execute 改写参数。

> "明确不做"清单和"做"清单一样重要。它避免插件与宿主争夺同一块地。

## 2. 底稿里那份跨 harness 机制清单

`_research/` 下三份文档（`oss-cli-agents.md`、`oss-harness-agents.md`、`cl4r1t4s-survey.md`）已覆盖：

- **CLI 型**：Claude Code、Codex CLI、Gemini CLI、opencode、Crush，外加 Pi。
- **框架型**：Aider、Cline、Roo/Kilo、OpenHands、SWE-agent、Goose、Continue、Letta/MemGPT、LangChain Deep Agents。
- **提示词工程**：64 个第三方泄露/重建的系统提示词，按厂商统计体积、XML 标签、MUST/NEVER 频次。

这些内容已在本地，Minds 不再重复抓取。下面只提炼**对 Minds 新增的**结论。

### 2.1 提示词规模是常态，不是异常【底稿】

CL4R1T4S 统计显示：Anthropic 8 个文件共 390 KB、167 个 XML 标签；OpenAI 11 个文件 184 KB；Claude Opus 4.6 单文件 98 KB / 1022 行。

含义：**不要指望用几百字提示词做出同等体验**。但也不该把 100 KB 塞进每轮 —— 正确做法是"短稳定前缀 + 按需加载的正文"（Skills / 分区 / 快照）。

### 2.2 缓存归因是最高杠杆的只读功能【底稿】

Claude Code 把缓存 miss 分为 expected rebuild（压缩、清旧工具结果）与真实 miss，并在 `/usage` 给出请求数、缓存输入占比、re-cached tokens。Manus 把 KV-cache 命中率称为生产 Agent 第一指标。

对 Minds：**成本面板是核心功能，不是附属功能**。数据源已有（OMP 的 `get_session_stats`、usage 相关 RPC），关键是把 miss 归因做对。

### 2.3 压缩要分四层，而不是"一刀切总结"【底稿】

1. 工具结果修剪（最早、最便宜）；
2. 阈值触发的摘要替换；
3. 常驻记忆块；
4. 外部化（文件系统 / archival）。

OpenHands 明确把"仅在达到阈值时压缩"作为缓存摊薄策略，实测每轮成本降到 <1/2。

### 2.4 防打转要按"动作-观察模式"识别，不是只比对相同调用【底稿】

OpenHands Stuck Detector 有五类模式与阈值（4+/3+/3+/6+）。只查"完全相同调用"会漏掉错误循环、A/B 乒乓、独白。

### 2.5 子代理不是越多越好，文档本身互相打架【底稿】

Anthropic 报告多代理 90.2% 增益；Cognition 明确反对碎片化上下文（"Actions carry implicit decisions"）。结论：做**委派触发器 + 结果契约**，不要盲目提高并行度。

## 3. 对 Minds 的启示（按可落地性排序）

| #   | 机制                              | 证据                                                            | Minds 落点             | 阶段 |
| --- | --------------------------------- | --------------------------------------------------------------- | ---------------------- | ---- |
| 1   | 成本面板 + 缓存 miss 归因         | 底稿（Claude/Manus）                                            | 会话面板的"用量"页     | P2   |
| 2   | 文件级 checkpoint / undo          | 底稿 + WorkBuddy `file-history` + Claude `file-history`【本机】 | 工作区面板             | P3   |
| 3   | 工具结果修剪（最便宜的压缩层）    | 底稿（ZCode / Claude）                                          | 会话管理               | P2   |
| 4   | 计划文档化（可审计）              | WorkBuddy `plans/*.md`【本机】                                  | 计划面板               | P5   |
| 5   | 卡死检测五模式                    | 底稿（OpenHands）                                               | Runtime 事件流监控     | P2   |
| 6   | hook 总线（用户可配生命周期脚本） | 底稿（五家收敛）                                                | 插件体系               | P4   |
| 7   | 技能自生产 / 自整理               | Qwen `/learn`、WorkBuddy `agent_created`                        | 技能管理               | P4–5 |
| 8   | 提示词分区 + 动态状态不进前缀     | DSH / OMP                                                       | 已符合（OMP 内部处理） | —    |

## 4. 一句话总结

这份插件证明了：**在别人的 Harness 上做插件，能补的最大价值是"工作方式"而不是"新工具"** —— 压缩策略、卡死检测、成本归因、checkpoint、计划纪律。Minds 自己就是 Harness 宿主，这些能力应该**内建**，而不是做成插件。
