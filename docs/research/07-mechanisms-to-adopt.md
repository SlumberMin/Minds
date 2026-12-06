# 可吸收机制总表

> 汇总 [06-harness-mechanics](06-harness-mechanics/README.md) 各篇的结论，落成"机制 → 证据 → Minds 落点 → 优先级"的一张表。
>
> 优先级定义：**P0** = Phase 1–2 就要有（影响基础体验）；**P1** = Phase 2–3；**P2** = Phase 3–4；**P3** = Phase 5 或以后。

## 0. 总览：六个必吸收的方向

| #   | 方向               | 一句话                                           | 代表机制                                                | 优先级 |
| --- | ------------------ | ------------------------------------------------ | ------------------------------------------------------- | ------ |
| 1   | **上下文分层**     | 稳定前缀 + 尾部注入 + 按需加载，三者缺一不可     | Skills 渐进披露、提示词分区、运行时快照                 | P0     |
| 2   | **可回退**         | 文件级 checkpoint 是长任务的刚需                 | shadow-git / file-history / rewind                      | P1     |
| 3   | **成本可观测**     | 缓存命中率与 miss 归因是生产 Agent 第一指标      | expected vs unexpected rebuild                          | P1     |
| 4   | **权限显式化**     | 逐路径三态规则比单一 yolo/ask 可控               | WorkBuddy `orderedRules`                                | P2     |
| 5   | **插件边界清晰**   | 声明式 manifest + 能力共享宿主 + 单一入口        | ZCode plugin.json + node_repl                           | P2     |
| 6   | **人设与记忆分层** | SOUL / IDENTITY / USER / MEMORY 各占一个文件     | Hermes、WorkBuddy                                       | P1     |
| 7   | **结构化边界**     | 审批带上路径清单、命令声明所需工具、插件校验越界 | Codex 审批 schema、Claude `allowed-tools`、ZCode 校验器 | P0     |

## 1. 按机制逐条

### A. 上下文与提示词

| ID  | 机制                                 | 证据                                                                                                                                                                                                       | 摘要                                                                                              | Minds 落点                                                      | 优先级 |
| --- | ------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ------ |
| A1  | **Skills 渐进披露**                  | 【本机】Claude `skills/`；【本机】ZCode `design/skills/design`；【底稿】多家收敛                                                                                                                           | 常驻只有 name + description（几十 token），命中才加载正文与资源；frontmatter 可声明 allowed-tools | 技能体系（Phase 4）；`crates/runtime` 里做技能目录快照          | P1     |
| A2  | **提示词分区 + 快照**                | 【本机】OMP `PromptSection{name,order,text}`；DSH 同构【底稿】                                                                                                                                             | 有身份/规则/工具指导等命名槽位；易变内容（AGENTS.md、技能目录）走 user 角色快照，不进系统提示词   | OMP 已内建，Adapter 只需正确映射事件                            | P0     |
| A3  | **`read_when` 元数据**               | 【本机】WorkBuddy SOUL/IDENTITY/USER 的 frontmatter                                                                                                                                                        | 文件声明"何时该被读"，取代"全塞 system prompt"                                                    | 人设/记忆层（Phase 3）                                          | P1     |
| A4  | **触发词 + 不适用场景**              | 【本机】WorkBuddy `skills/*/SKILL.md`                                                                                                                                                                      | description 写明"当用户提到 X 时使用"与"不适用于 Y"，提升选择准确率                               | 技能编辑器校验（Phase 4）                                       | P1     |
| A5  | **动态状态不进前缀**                 | 【本机】OMP【底稿】DSH 文档                                                                                                                                                                                | AGENTS.md / 技能目录 / todo 每步刷新但不改系统提示词                                              | 已符合；UI 不要诱发频繁系统提示词变化                           | P0     |
| A6  | **提示词规模分层**                   | 【底稿】CL4R1T4S 统计                                                                                                                                                                                      | 大提示词是常态（Anthropic 390 KB / 8 文件），但应拆成稳定前缀与按需正文                           | 不追求"短提示词"，追求"正确分层"                                | P1     |
| A7  | **技能元数据有硬预算**               | 【本机】Claude bundle：listing 占上下文默认 1%、超预算自动截断 description；ZCode `zcode.cjs`：`description > 1024` 字符直接丢弃、清单只展示约 250 字符；frontmatter 仅 5 键白名单（多键失去自动加载资格） | 技能数量上来后，元数据本身就是上下文成本；必须有预算与截断规则                                    | 技能校验器与目录快照（Phase 4）：写入上限、超限告警、白名单校验 | P1     |
| A8  | **Repo Map：个性化 PageRank 选定义** | 【本机】Aider `repomap.py:471-545`：五个权重系数（被提及 ×10、像标识符 ×10、私有 ×0.1、定义处 >5 ×0.1、引用者在 chat ×50）+ `sqrt(num_refs)` 衰减；无 chat 文件时预算 ×8                                   | 用"名字 + 引用关系"就能低成本地给出仓库形状                                                       | `crates/repo-map`（Phase 3），系数可配                          | P1     |
| A9  | **压缩策略可切换实现**               | 【本机】LLMLingua `prompt_compressor.py:69-124`：同一个 `PromptCompressor` 通过 `use_llmlingua2` 切换两代；默认仍是一代模型                                                                                | 压缩策略应是可替换实现，不是写死一种                                                              | 若做压缩层（Phase 5），接口先行                                 | P2     |
| A10 | **提示词压缩：生成式降级为分类**     | 【本机】LLMLingua-2：GPT-4 蒸馏标注 + BERT 级编码器做 token 保留/删除二分类；不生成文本，故不引入幻觉；比一代快 3–6×                                                                                       | 压缩要不引入新文本                                                                                | 同上；必须先有"原文可回查"                                      | P2     |
| A11 | **外部文档按时取、不按"最新"取**     | 【本机】context7：同一能力同时以 skill / MCP 两种形态分发；仓库含 `packages/pi` 适配                                                                                                                       | 模型幻觉 API 的根因是文档过期                                                                     | 文档工具（Phase 4），接口带版本参数                             | P1     |

### B. 会话、压缩与记忆

| ID  | 机制                                         | 证据                                                                                                                                            | 摘要                                             | Minds 落点                                       | 优先级 |
| --- | -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ | ------------------------------------------------ | ------ |
| B1  | **四层压缩流水线**                           | 【底稿】Claude / OpenHands / Letta                                                                                                              | 工具结果修剪 → 阈值摘要 → 常驻记忆块 → 外部化    | 会话面板的上下文面板（Phase 2）                  | P1     |
| B2  | **双阈值触发**                               | 【底稿】Crush 源码常数                                                                                                                          | 窗口 >200k 留 20k；≤200k 按 20%；窗口未知跳过    | 若 Minds 自带压缩策略时采用；OMP 已有 compaction | P2     |
| B3  | **增量摘要**                                 | 【底稿】opencode `keep.tokens=15000`                                                                                                            | 后续压缩只总结"上次 checkpoint 以来"，不整篇重写 | 参考 OMP compaction 的现状，不重复实现           | P2     |
| B4  | **后台预压缩**                               | 【底稿】opencode `background_compaction`                                                                                                        | 阈值前约 60k token 异步生成摘要，到阈值原子换入  | OMP 内部能力，UI 只需展示状态                    | P2     |
| B5  | **SQLite + FTS5 + trigram 检索**             | 【本机】Hermes `state.db`                                                                                                                       | 词级 + 子串双索引，中英文都能查                  | `crates/session-index`（Phase 2）                | P1     |
| B6  | **reasoning 分列 + token_count 落库**        | 【本机】Hermes messages 表                                                                                                                      | 思考与正文分开存；每条消息记 token               | 会话视图与统计（Phase 2）                        | P1     |
| B7  | **只追加日志**                               | 【本机】OMP JSONL 树；【底稿】DSH append-only                                                                                                   | 会话是唯一事实来源，可审计、可分叉               | 已由 OMP 提供，不改写                            | P0     |
| B8  | **跨会话记忆分层**                           | 【本机】Hermes `memories.db`；WorkBuddy `MEMORY.md`                                                                                             | 长期记忆单独存，按项目/全局分作用域              | 记忆页（Phase 3）                                | P1     |
| B9  | **压缩用边界节点而非删消息**                 | 【本机】Claude `compact_boundary` 记录（含 `preTokens` / `postTokens` / `preservedSegment`），旧行仍在盘上                                      | 压缩不破坏可审计性，可回看压缩前原文             | 会话多轨视图（Phase 2）；OMP 侧只做展示          | P1     |
| B10 | **文件级 checkpoint 的寻址方案**             | 【本机】Claude `file-history/<session>/<sha256(abs_path)[..16]>@vN`，三组样本验证命中                                                           | 用路径哈希做键，与对话回滚解耦                   | `crates/runtime/src/checkpoint.rs`（Phase 3）    | P1     |
| B11 | **记忆分层 + 按需下钻**                      | 【本机】OpenViking L0/L1/L2（`.abstract.md` / `.overview.md`）；claude-mem index→timeline→details（50–100 vs 500–1000 tokens）；TencentDB L0–L3 | 先看目录再读详情，token 只花在打开的东西上       | `crates/memory`（Phase 3）                       | P1     |
| B12 | **记忆以 Markdown 为主，embedding 只做索引** | 【本机】OpenViking、TencentDB（顶层 `persona.md`）、Acontext 都把顶层做成可读可编辑文本                                                         | 用户要能检查并修正 Agent 的记忆                  | 同上；导出为标准 Markdown                        | P1     |
| B13 | **压缩必须可逆**                             | 【本机】TencentDB `node_id` 可从顶层符号回到底层原文；OpenViking 可 `read` 原文                                                                 | 压缩不能变成信息黑洞                             | 记忆与会话压缩                                   | P1     |
| B14 | **混合检索：FTS + 向量 + RRF 融合**          | 【本机】claude-mem（SQLite FTS5 + Chroma）；TencentDB `recall.strategy: hybrid`（BM25 + vector + RRF）                                          | 纯向量搜不准关键词，纯关键词搜不中语义           | 会话与记忆检索                                   | P1     |
| B15 | **记忆注入有预算（条数/字符/超时）**         | 【本机】TencentDB：结果受 item 数、字符预算、超时三重限制                                                                                       | 防止记忆挤爆上下文                               | 记忆注入层                                       | P1     |

### C. 工具、循环与安全

| ID  | 机制                                       | 证据                                                                                                                               | 摘要                                            | Minds 落点                            | 优先级       |
| --- | ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- | ------------------------------------- | ------------ |
| C1  | **逐路径 read/write/delete 三态规则**      | 【本机】WorkBuddy `sandbox.orderedRules.file`                                                                                      | 读允许、写要问、删要问；preset 与用户自定义分离 | 权限页（Phase 4），以可视化规则表呈现 | P2           |
| C2  | **审批模式谱系**                           | 【公开】Qwen 五档；OMP 四档                                                                                                        | plan → 逐次确认 → 自动编辑 → 分类器 Auto → YOLO | 权限页档位选择 + 常驻显示当前档       | P1           |
| C3  | **卡死检测五模式**                         | 【底稿】OpenHands Stuck Detector                                                                                                   | 相同调用、错误循环、A/B 乒乓、独白、压缩死循环  | Runtime 事件监控（Phase 2）           | P1           |
| C4  | **hooks 生命周期总线**                     | 【本机】Claude `~/.claude/hooks`；【本机】ZCode `hooks.json`；【底稿】五家收敛                                                     | 事件 → 脚本 → JSON 裁决；exit 2 硬阻断          | 插件体系（Phase 4）                   | P2           |
| C5  | **沙箱后端可插拔**                         | 【本机】Hermes `terminal.backend`（local/docker/modal/daytona）                                                                    | 同一套工具，执行环境可换                        | `crates/runtime` 的能力抽象           | P2           |
| C6  | **工具依赖懒安装 + 导入降级**              | 【本机】Hermes `tools.lazy_deps`                                                                                                   | 首次使用才装依赖；缺依赖只禁用该工具            | 插件加载器（Phase 4）                 | P2           |
| C7  | **编辑后校验回路**                         | 【底稿】Aider `max_reflections=3`、SWE-agent                                                                                       | 写成功即跑 lint/test，失败回灌，限次            | 工作流（Phase 5）或内置规则           | P2           |
| C8  | **本地接口默认鉴权**                       | 【公开】Qwen daemon 的反面                                                                                                         | 回环监听也要 token                              | `crates/runtime` 若开本地端口         | P1           |
| C9  | **常驻 worker 替代一次性进程**             | 【本机】dsh-pilot `desktop-worker.ps1` 实测：每次 0.9 s 的进程启动 + C# 编译 → 6–12 ms                                             | 热路径上的子进程必须复用；协议一行一 JSON       | 工具宿主 / PTY / 执行面（Phase 3）    | P1           |
| C10 | **非幂等操作不静默重试**                   | 【本机】dsh-pilot：请求送达后 worker 死掉 → 按失败上报而非重放（可能已生效）；截图无副作用才重试                                   | "可能已经生效"是重试的禁区                      | 工具执行层与审批（Phase 1–2）         | P0           |
| C11 | **跨进程文本协议的编码纪律**               | 【本机】dsh-pilot：PowerShell 控制台按 locale(936) 解码，UTF-8 BOM 导致 base64 失败 → 显式 `StreamReader(UTF8, …)`                 | Windows 上 Rust↔子进程一律显式 UTF-8            | `crates/runtime` 进程通信             | P1           |
| C12 | **插件跑在宿主内 → 每日 @next 加载冒烟**   | 【本机】dsh-pilot `compat.yml`：每日装 registry 当日 `@next`，跑 check-peers / smoke / render-smoke                                | 进程内插件的运行时就是宿主 API                  | 插件体系 CI（Phase 4）                | P1           |
| C13 | **peer 范围要同时过宿主 gate 与 npm/pnpm** | 【本机】dsh-pilot `check-peers.mjs`：`includePrerelease:true` 与默认规则对 prerelease 判定不同，能过 gate 却装不上；解法是按代拆 ` |                                                 | ` 分支                                | 双评估器校验 | 插件发布（Phase 4） | P1  |

### D. 权限之外的"可回退"与"可解释"

| ID  | 机制                         | 证据                                                                                         | 摘要                                            | Minds 落点            | 优先级 |
| --- | ---------------------------- | -------------------------------------------------------------------------------------------- | ----------------------------------------------- | --------------------- | ------ |
| D1  | **文件级 checkpoint / undo** | 【本机】WorkBuddy `file-history/`；Claude `~/.claude/file-history`；【底稿】Cline shadow-git | 每步或每写前快照；按被改路径回滚                | 工作区面板（Phase 3） | P1     |
| D2  | **计划文档化 + 可审计**      | 【本机】WorkBuddy `plans/*.md`（含"核实结论：成立/部分成立/不成立 + 证据锚点"）              | 计划是文档，有基准与验收                        | 计划面板（Phase 5）   | P3     |
| D3  | **成本面板（miss 归因）**    | 【底稿】Claude `/usage`、Manus                                                               | expected rebuild vs 真实 miss；re-cached tokens | 会话用量页（Phase 2） | P1     |
| D4  | **压缩账本**                 | 【底稿】Claude / ZCode                                                                       | 每次压缩前后 token、成本、保留率                | 同上                  | P2     |
| D5  | **非破坏性迁移**             | 【公开】Kimi `migrate`                                                                       | 旧数据只读、不修改、不删除                      | 写进迁移原则（ADR）   | P0     |

### E. 多 Agent / 多 Runtime

| ID  | 机制                                                     | 证据                                                                                                                | 摘要                                       | Minds 落点                                                | 优先级 |
| --- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ | --------------------------------------------------------- | ------ |
| E1  | **子代理独立上下文 + 摘要回传**                          | 【底稿】Claude subagents、DSH                                                                                       | 深度探索不进主上下文，只回 1–2k token      | OMP 已有 `task`，Adapter 展示                             | P1     |
| E2  | **跨 harness 子代理**                                    | 【底稿】DSH 可把 Codex / Claude 当子代理                                                                            | 子代理可以是另一个 Runtime                 | Phase 5 验证适配器抽象                                    | P3     |
| E3  | **多模型隔离 worktree 对比**                             | 【公开】Qwen Agent Arena                                                                                            | 同任务多模型并排跑、选优                   | Phase 5                                                   | P3     |
| E4  | **目标 + 独立 verifier + 预算**                          | 【公开】Qwen Goals；【底稿】ZCode Goal Mode                                                                         | 完成由独立验证器判定，不靠主 Agent 自评    | 自动化工作流（Phase 5）                                   | P3     |
| E5  | **多端接入同一会话**                                     | 【公开】Qwen daemon + SSE                                                                                           | 会话在服务端，客户端只是视图               | 已符合（Rust 侧会话槽位）                                 | P1     |
| E6  | **结构化审批清单**                                       | 【本机】Codex `CommandExecutionRequestApprovalParams`（read/write 路径 + globScanMaxDepth + 网络）                  | 审批携带"将读写哪些路径"，UI 可精确呈现    | `packages/runtime-contract` 的 `Approval`（Phase 1 定对） | P0     |
| E7  | **协议自检 + 诊断命令**                                  | 【本机】Codex `doctor`（安装/配置/认证/运行时四合一）                                                               | 一键输出可复制的问题报告                   | 诊断页（Phase 2）                                         | P1     |
| E8  | **会话能力对齐 list / fork / revert / compact / inject** | 【本机】Codex `Thread*` 方法；OMP 缺 list/revert                                                                    | 领域能力位按此定义，Runtime 缺的由索引层补 | Runtime Adapter 能力位（Phase 1–2）                       | P1     |
| E9  | **事件族划分 + 快照/增量双轨**                           | 【公开】AG-UI 1.0：31 个事件 8 个族；`STATE_SNAPSHOT` / `STATE_DELTA`（JSON Patch）；只有生命周期事件是必需的       | 长会话下状态必须能增量同步；能力应分级     | `packages/runtime-contract` 的事件模型（Phase 1）         | P0     |
| E10 | **生成式 UI = 白名单组件，不是代码**                     | 【公开】A2UI：catalog "caps the widgets the agent is allowed to compose"；明确禁用可执行代码                        | 安全边界是"组件清单"                       | 渲染层（Phase 2 起）；默认 Controlled 档                  | P0     |
| E11 | **前端工具作为 Agent 输入的一部分**                      | 【公开】AG-UI `RunAgentInput` 携带前端工具与共享状态；CopilotKit 的"前端工具"                                       | UI 动作应能被模型调用                      | bridge 工具注册（Phase 1–2）                              | P1     |
| E12 | **chunk 级流式，而非只发完整消息**                       | 【公开】AG-UI `*_CHUNK`；Vercel AI SDK 的 UI message stream                                                         | 文本与工具调用都要可分块                   | 领域事件定义（Phase 1）                                   | P1     |
| E13 | **规格 + 可检查验收标准独立于 Runtime**                  | 【公开】Ouroboros：Seed（含 checkable acceptance criteria）+ staged evaluation + ambiguity gate，支持 14 个 Runtime | 验收标准是领域对象，不属于任何 Runtime     | `packages/runtime-contract` 的 `Goal`（Phase 1 定型）     | P1     |
| E14 | **工作流可持久化暂停 / 恢复**                            | 【本机】Mastra workflow suspend/resume：用 storage 记住执行状态，可无限期暂停                                       | 审批悬挂与长任务的前提                     | 自动化工作流（Phase 5），`crates` 侧状态存储              | P2     |
| E15 | **人机并行浏览器（而非接管）**                           | 【本机】ego-lite：Spaces 隔离，Agent 不抢焦点，复用真实登录态；以 skill + CLI 分发                                  | 用户与 Agent 共用而非争夺                  | 浏览器能力（Phase 5）                                     | P2     |
| E16 | **依赖选型先看维护状态**                                 | 【本机】Reasonix 已于 2026-11-12 停止维护（star 数不低）                                                            | 热度 ≠ 可依赖                              | 依赖评审（持续）                                          | P0     |
| E17 | **一个 API，三种消费方（UI / CLI / Agent）**             | 【本机】Codex Taskboard（Tauri）：同一 HTTP API 服务 React UI、`taskctl` CLI 与内置 Skill                           | 能力只做一套接口，三种消费方               | 任务板、工作区、技能等所有能力（Phase 3 起）              | P1     |
| E18 | **区分一次性会话与长期驻留 Agent**                       | 【本机】DS-Bot：多个 long-lived bots + Chief 协调 + 群聊，桌面应用或 DSH 插件双形态                                 | 多 Agent 不是"多开几个会话"                | Agent 管理（Phase 3）                                     | P2     |

### F. 插件与人设

| ID  | 机制                                                      | 证据                                                                                                                                | 摘要                                                             | Minds 落点                                               | 优先级 |
| --- | --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | -------------------------------------------------------- | ------ |
| F1  | **声明式插件 manifest**                                   | 【本机】ZCode `plugin.json`、WorkBuddy `marketplace.json`                                                                           | name/version/description/i18n/skills/license；marketplace 列插件 | 插件体系（Phase 4）                                      | P3     |
| F2  | **能力共享宿主**                                          | 【本机】ZCode `node-repl-host`（一个 `js` 工具 + 领域 bridge）                                                                      | 浏览器与电脑控制共用一个 JS 执行宿主，避免重复实现               | 工具宿主设计（Phase 3）                                  | P2     |
| F3  | **技能自生产 / 自整理**                                   | 【本机】WorkBuddy `agent_created: true`；【公开】Qwen `/learn` `/curator`                                                           | Agent 把踩坑固化成技能，并定期整理                               | 技能管理（Phase 4–5）                                    | P3     |
| F4  | **四层人设文件**                                          | 【本机】WorkBuddy SOUL/IDENTITY/USER/MEMORY；Hermes SOUL                                                                            | 身份、画像、长期记忆分开，可读可改可迁移                         | 工作区设置页（Phase 3）                                  | P1     |
| F5  | **场景入口模式**                                          | 【本机】WorkBuddy `welcomeMode` code/work/design                                                                                    | 按场景切换人设与工具集，而非一个万能首页                         | 首页（Phase 3）                                          | P2     |
| F6  | **设计质量守门**                                          | 【本机】ZCode design-plugin：anti-ai-slop 七宗罪、五种必做状态、`design-lint.mjs`                                                   | 用可执行 lint + 明确反模式清单守住 UI 质量                       | **已吸收**：`docs/design/craft/`、`scripts/design-lint/` | P0     |
| F7  | **插件安装校验三线**                                      | 【本机】ZCode `validate-plugin.mjs`：symlink 逃逸、占位符、资源越界                                                                 | 装插件前检查"是否真的实现、是否越界"                             | 插件安装器（Phase 4）                                    | P2     |
| F8  | **命令级工具白名单**                                      | 【本机】Claude `commands/*.md` 的 `allowed-tools: Exec(git status, git diff, ...)`                                                  | 命令声明所需工具与子命令，宿主据此授权                           | 斜杠命令 / 工作流（Phase 4）                             | P1     |
| F9  | **hook 的 statusMessage**                                 | 【本机】Claude `settings.json` hooks 的 `statusMessage` + `timeout`                                                                 | 长任务 hook 执行时给用户明确反馈，避免"界面卡住"                 | hooks 总线 + 进度提示（Phase 4）                         | P1     |
| F10 | **exit code 语义随事件不同**                              | 【本机】Claude 33 个 hook 事件，exit 2 在 PreToolUse=阻断调用、PostToolBatch=停止 loop、PreCompact=阻断压缩、TeammateIdle=阻止 idle | 统一"exit 2 即阻断"会抄错；必须逐事件定义                        | hooks 总线契约表（Phase 4）                              | P1     |
| F11 | **能力宿主的两种 JS 生命周期**                            | 【本机】ZCode：核心 `js` 持久（顶层声明跨调用保留）/ `node_repl` 的 `js` 每次新 kernel（靠 agent+tab 重建）                         | 持久 REPL 与能力沙箱是两种东西，共用 schema 但生命周期相反       | 工具宿主（Phase 3）                                      | P1     |
| F12 | **交付尺寸契约（比例显式化）**                            | 【本机】dsh-pilot `<delivered_scale>`：图片在插件放手后仍会被宿主再缩，故预测管道尺寸并告知乘数；仅 1:1 时才承诺"照用坐标"          | 多道处理的视觉数据坐标系会漂移，必须显式告知比例                 | 视觉类工具与预览（Phase 3–5）                            | P1     |
| F13 | **截图坐标刻度尺 + 帧哈希去重**                           | 【本机】dsh-pilot：每 200px 刻度标注**屏幕坐标**（压缩后仍有效）；`frameHash` 相同则 `unchanged: true` 且告知"旧图坐标仍有效"       | 减少 token 与"重猜坐标"的漂移                                    | 桌面/浏览器截图产物（Phase 5）                           | P2     |
| F14 | **风险先声明后强制 + dryRun + 遇错即停**                  | 【本机】dsh-pilot `sequenceRisk()`：批次与步骤取最大风险，medium/high 在碰桌面**之前**拒绝，除非 `confirm: true`                    | 模型自报风险、工具强制执行                                       | 桌面/浏览器控制的审批（Phase 5）                         | P2     |
| F15 | **取消穿透所有等待点**                                    | 【本机】dsh-pilot：Esc 写取消令牌，逐步轮询（拖拽中、等待中、截图前），拖拽在 `finally` 释放                                        | 中止后傻等 settle 会让"圆环还在转"，用户以为没停                 | 长动作可中断性（Phase 2–5）                              | P1     |
| F16 | **符号级编辑优于文本编辑**                                | 【本机】Serena：基于 LSP 的符号检索/改名/移动；文档称"把脆弱的文本手术变成更自信的修改"                                             | 复用社区 LSP 而非自建解析器                                      | 代码智能与编辑预览（Phase 3）                            | P1     |
| F17 | **结构化改写应是一等 UI 能力**                            | 【本机】ast-grep 的 AST 模式；OMP 已有 `ast_grep` / `ast_edit`                                                                      | diff 视图应标注"AST 改写，命中 N 处"                             | 编辑预览（Phase 3）                                      | P1     |
| F18 | **工具要"带凭据的会话"，且与 Runtime 解耦**               | 【本机】Composio：per-user sessions + 1000+ toolkits + provider adapters（OpenAI/Claude/Vercel/LangChain）                          | 同一工具集可接多个 Agent 框架                                    | 工具层（Phase 4）                                        | P2     |
| F19 | **技能格式遵循 Agent Skills 开放标准**                    | 【本机】`agentskills/agentskills`：`SKILL.md` + scripts/references/assets；三阶段加载（discovery → activation → execution）         | 技能跨产品可复用，不要自定义格式                                 | 技能体系（Phase 4）                                      | **P0** |
| F20 | **第三方 UI 走 iframe 沙箱**                              | 【公开】MCP Apps：`ui://` 资源 + sandboxed iframe + 双向通知，规范 `2026-01-26` 已 Stable                                           | 开放通道与原生白名单组件并存                                     | 渲染层（Phase 3–5）                                      | P2     |
| F21 | **工作流用检查点式恢复，非确定性重放**                    | 【本机】DBOS：step 检查点存 Postgres，无需编排服务器；对比 Temporal 的确定性重放                                                    | 桌面应用不适合内置编排服务器                                     | 自动化工作流（Phase 5）                                  | P2     |
| F22 | **审批挂起应是持久化等待**                                | 【本机】DBOS `recv(timeout)`：等待通知 + 超时；Mastra 的 suspend/resume 用 storage 记状态                                           | 内存 Promise 一崩就没了                                          | 审批与工作流（Phase 2、5）                               | P1     |
| F23 | **产出标准 OTel span，不绑定可观测性后端**                | 【本机】OpenLLMetry 是 OTel 的 LLM 语义约定；Langfuse / Phoenix 都基于 OTel 消费                                                    | 用户自选后端；本地数据不被 SaaS 锁定                             | `crates/telemetry`（Phase 2）                            | P1     |
| F24 | **代码执行区分可信与不可信**                              | 【本机】E2B（云端隔离沙箱 SDK）；OMP 的 `eval` 是本机进程                                                                           | 高风险代码不应直接跑在本机工作区                                 | 工具执行层（Phase 3）                                    | P2     |
| F25 | **搜索工具要三层能力 + keyless 默认**                     | 【本机】local-search-mcp（search / fetch / browser-backed / research）；agent-web-search 默认 keyless（ddgs / exa / parallel）      | 只有 `search` 不够；无 key 也要能用                              | `web_search` 工具（Phase 4）                             | P2     |
| F26 | **文档三件套：索引 / 操作 / 全量参考**                    | 【本机】agent-web-search：`llms.txt`（索引）+ `SKILL.md`（操作）+ `llms-full.txt`（全量）                                           | 文档本身就是接口                                                 | 所有内置能力的文档规范                                   | P1     |
| F27 | **没有 LICENSE 的仓库不复用代码**                         | 【本机】local-search-mcp 未声明许可证                                                                                               | 法律上不可用                                                     | 依赖评审                                                 | P1     |
| F28 | **八项原语自检平台完整性**                                | 【本机】六个平台 SDK 收敛出：Agent 定义、工具/MCP、子 Agent/Handoff、记忆、沙箱、追踪、人工介入、持久执行                           | 这就是"生产级平台"的完整清单                                     | 架构评审（Phase 1 起）                                   | P1     |
| F29 | **Agents-as-tools 与 Handoffs 是两种委派**                | 【本机】OpenAI Agents SDK 区分二者：前者父 Agent 保留控制权，后者转移控制权                                                         | 语义不同，不能混用                                               | Agent 管理（Phase 3）                                    | P1     |
| F30 | **Guardrails（内容）与审批（动作）分两层**                | 【本机】OpenAI Agents 的 Guardrails 校验输入输出；OMP 的审批管工具权限                                                              | 内容安全 ≠ 动作权限                                              | 安全模型（Phase 4）                                      | P1     |
| F31 | **浏览器：独立窗口 + 标签页显式借用/归还**                | 【本机】Tencent BrowserSkill（Rust）：Agent Window 独立，已有标签显式借用并在任务结束时归还                                         | 比"接管用户窗口"更干净的人机共享                                 | 浏览器能力（Phase 5）                                    | P2     |
| F32 | **工作流用"对话 + 画布"双模式**                           | 【本机】FlowGram Desktop（字节）：聊天描述任务 + 画布精修节点/条件/并行/循环，带单节点调试与历史快照                                | 不是二选一                                                       | 工作流（Phase 5）                                        | P2     |
| F33 | **空闲休眠 + 按需唤醒**                                   | 【本机】Cloudflare Agents（Durable Objects）：每用户/会话一个 Agent，空闲休眠，按需唤醒                                             | Runtime 进程应可回收并恢复                                       | 会话与 Runtime 管理（Phase 2）                           | P1     |
| F34 | **一个 server，多端客户端**                               | 【本机】T3 Code（90.9k★）：apps/ 下 server + desktop + mobile(Expo) + web，所有客户端看同一批 threads；ORCA / PASEO 同构            | 会话在服务端，客户端只是视图，多端是自然延伸                     | 会话架构（Phase 1 定型）                                 | P1     |
| F35 | **ACP 是第二 Runtime 的首选接入方式**                     | 【本机】T3 `providers-acp.md`：接 ACP Registry，已支持 Pi（OMP 上游）；v2 preview 协商、自动回退 v1                                 | 不要为每家写自定义适配                                           | Runtime Adapter 第二适配器（Phase 5）                    | P1     |
| F36 | **Agent 安装到 `<home>/tools/<id>/<version>/` + SHA-256** | 【本机】T3：Registry 更新后台检查、下次刷新安装、可 Executable override 用自己的二进制                                              | 版本化目录 + 校验                                                | 插件/Agent 缓存（Phase 4）                               | P2     |
| F37 | **四档权限 + 路径范围控制自动批准**                       | 【本机】T3：Supervised / Auto-accept edits（只批 thread 文件夹内）/ Auto / Full access                                              | 比"全有或全无"精确，与 OMP always-ask-cached 同源                | 权限页（Phase 4）                                        | P1     |
| F38 | **本地服务默认 localhost + 配对码且不进日志**             | 【本机】T3：默认只绑回环，`t3 up --lan` 才开 LAN 且提示"gated by pairing"；"Pairing codes are never written to logs"                | 本地服务安全基线                                                 | 若开本地端口（Phase 1 起）                               | P1     |
| F39 | **Chat ⇄ Terminal 共享同一会话**                          | 【本机】ORCA（159.8k★）：Chat UI 与原始 CLI 可双向切换且不丢上下文                                                                  | GUI 与 TUI 是同一会话的两种视图                                  | 若支持 OMP TUI 接管（Phase 3）                           | P2     |
| F40 | **Design Mode：点选元素取 HTML/styles/selector**          | 【本机】ORCA：在浏览器里点元素，复制其 HTML、样式、选择器贴进 Agent 对话                                                            | 设计→代码的桥梁                                                  | 浏览器面板（Phase 5）                                    | P2     |
| F41 | **Coordinator / Worker 角色显式化**                       | 【本机】ORCA：一个 Agent 拆任务，worker agents 在各自 workspace 执行并回收结果；PASEO 更进一步允许 Agent 自建 worktree 并互相对话   | 比"用户手动派发"更强的自动化，但需更严权限                       | Agent 管理（Phase 3）                                    | P1     |

## 2. 与 Minds 现有架构的对应

| Minds 组件           | 已具备                         | 本清单新增                                    |
| -------------------- | ------------------------------ | --------------------------------------------- |
| `crates/runtime`     | Runtime 发现、fail-closed 分类 | 会话槽位、事件泵、本地接口鉴权、终端后端抽象  |
| `crates/runtime-omp` | （Phase 1）                    | 审批分类、能力归一、压缩/成本状态映射         |
| `apps/desktop`       | 骨架、主题、Runtime 检测       | 会话视图、用量面板、权限页、技能/插件页       |
| `packages/ui`        | token、Glass、主题             | 状态覆盖（五种态）、anti-slop 检查、动效纪律  |
| `docs/design`        | 设计语言总纲                   | craft 规则（已吸收）、设计系统清单、lint 基准 |

## 3. 建议的执行顺序

1. **Phase 1 内**：把 A2/A5（提示词分区映射）与 C8（本地鉴权）做进 OMP 适配器；把 F6 的 lint 接入 CI。
2. **Phase 2 内**：B5/B6（会话索引）、D3（用量面板）、C3（卡死检测）、E5（多窗口会话归属）。
3. **Phase 3 内**：D1（checkpoint）、F4（人设分层）、F5（场景入口）、F2（工具宿主）。
4. **Phase 4 内**：A1/A4（技能体系）、C1/C4（权限规则表 + hooks）、F1/F3（插件与技能自管理）。
5. **Phase 5**：D2（计划文档化）、E2/E3/E4（跨 Runtime、多模型对比、独立 verifier）。

## 4. 明确不吸收的

| 机制                            | 原因                                                                 |
| ------------------------------- | -------------------------------------------------------------------- |
| daemon 默认无鉴权（Qwen）       | 反面案例，仅作为警示                                                 |
| 每步动态工具集                  | 破坏前缀缓存（多份底稿共识）                                         |
| 全量重写式摘要                  | 信息单调衰减（ACE 论文）                                             |
| 打补丁式集成（OMP Studio 路线） | 见 [ADR-0001](../process/adr/0001-integrate-omp-via-official-rpc.md) |
| 无上限的并行子代理              | 上下文碎片化，收益不确定（Anthropic vs Cognition 分歧）              |

## 5. 变更记录

- 2026-12-06：初版。基于 OMP / 三 GUI 参考项目之外的 8 家 harness 调研与用户插件底稿。
