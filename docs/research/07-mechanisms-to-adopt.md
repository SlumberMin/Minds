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
- 2026-12-09：对照 `main@bd6b78d` 核查 A1–F41 共 103 项，补记可用入口、缺口与 dsh-workflow-boost 的接入位置。

## 6. 2026-12-09 落地核查

核查以应用入口或实际调用链为准。“已接”表示能从产品入口或宿主路径触发。“OMP 提供”表示已有的引擎能力。“部分”包含已有入口但执行范围或结果还需要验证的情况。“未接”指本次审查在 Minds 中没有找到对应路径。预留目录、UI 菜单、类型和上游源码各自只能证明其所在层。安装版首会话的实测见[发布路径复审](08-minds-audit.md#2026-12-09-安装版与发布路径复审)。

### 早期两款 OMP GUI 的复用清单

- **omp GUI。** 已实现流式 Markdown 的稳定块与尾块、会话分支树、斜杠命令、快捷键注册、事件合批以及 Rust 会话监督。Markdown 是按原理开发的本地实现，见迁移计划的取舍说明。会话索引缓存和监听已接，同 cwd 漏列需要修。进程池接管仍有归属和事件交接风险。模型配置以 OMP 官方读取和 RPC 选模型为主，桌面尚无等价的完整 Provider 编辑器。错误分类已有原型，首轮引导和错误恢复还没闭环。[复用清单](04-comparison-and-reuse.md#5-复用决策清单) · [Markdown 取舍](../process/migration-plan.md#L58) · [会话索引](../../crates/runtime-omp/src/session_index.rs#L131)
- **OMP Studio。** 工作区注册表、类型化命令、审批与表单队列、部分 IPC 校验已接。宿主级审批仲裁与回执防重只有部分行为，权限判定仍依赖卡片，预热也不是完整的 per-session 进程所有权。Rust PTY 已接，完整跨进程权限隔离与沙箱未验收。集成继续由官方 Rust RPC 客户端承担。[交互队列](../../apps/desktop/src/features/shell/ui/context-panel.tsx#L150) · [宿主答复入口](../../apps/desktop/src-tauri/src/commands/session.rs#L360) · [复用与舍弃决定](04-comparison-and-reuse.md#53-借鉴--omp-studio-的设计)

### 103 项机制的去向

| 机制编号                    | 本次核查                                                                                                                                                                                                                                                                                                                |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1、A2、A5                  | **OMP 提供。** 提示词分区和快照沿用引擎。Minds 有 Skill 发现与启停，Skill 正文何时载入由 OMP 决定。没有额外的 Minds 预算控制。[Skills 管理](../../apps/desktop/src/features/settings/ui/skills-section.tsx#L12)                                                                                                         |
| A3、A4、A6、A7              | **未接。** WorkBuddy 的 `read_when`、触发与排除校验、Claude/ZCode 的元数据预算仍是准则，没有人设加载器或 Skill 编辑校验入口。                                                                                                                                                                                           |
| A8                          | **未接。** 当前文件树和会话搜索各自服务浏览与查对话，没有 Aider/自研 Repo Map 的符号图、排序或增量预算输出。                                                                                                                                                                                                            |
| A9、A10、A11                | **未接。** Minds 没有 LLMLingua 策略层，也没有内置带版本的 Context7 查文档动作。用户管理的外部 MCP 已有入口。[MCP 管理](../../apps/desktop/src/features/settings/ui/mcp-section.tsx)                                                                                                                                    |
| B1、B2、B3、B4、B9          | **部分由 OMP 提供。** OMP 有原生压缩。Minds 没有把 OpenHands/Letta 四层、Crush 双阈值或 OpenCode 后台增量策略逐项移植，也没有 Claude 式压缩前后回看视图。                                                                                                                                                               |
| B5                          | **以扫描替代。** Hermes 的 SQLite/FTS5/trigram 未采用，当前是有预算的 JSONL 扫描，可查中文子串。先修漏会话再量大库。[搜索](../../crates/runtime-omp/src/search.rs#L80)                                                                                                                                                  |
| B6、B7                      | **部分。** OMP JSONL 保有只追加历史，界面区分思考与正文并聚合用量。Hermes 的分列数据库未采用。[历史回放](../../crates/runtime-omp/src/offline_history.rs) · [用量](../../apps/desktop/src/features/conversation/ui/usage-panel.tsx)                                                                                     |
| B8、B11、B12、B13、B14、B15 | **未接。** OpenViking、claude-mem、TencentDB、Acontext 的项目与全局记忆、可回原文的分层、混合召回及注入预算未形成 Minds 产品入口。                                                                                                                                                                                      |
| B10、D1                     | **部分。** 编辑器保存与恢复前有快照，Agent 写文件前的普遍 checkpoint 没有接通。Claude 按路径稳定寻址的设计也还缺工作区隔离。[快照命令](../../apps/desktop/src-tauri/src/commands/workspace.rs#L139)                                                                                                                     |
| C1、C2、F37                 | **部分。** WorkBuddy 三态路径规则、OMP 审批档位与可见标记已接。最终答复仍需宿主校验，预热参数和当前实际权限还可能不一致。T3 的工作区内定向自动批准未验收。[规则](../../apps/desktop/src/features/settings/model/path-rules.ts#L143) · [审批](../../apps/desktop/src/features/conversation/ui/interaction-card.tsx#L274) |
| C3                          | **已接检测。** OpenHands 五种模式已有 detector，宿主将检测结果转为提示。重复压缩的识别依赖运行时事件，需用真录帧核对，当前实现也没有自研插件的预算和分阶段干预。[检测器](../../crates/runtime/src/stuck.rs#L48) · [接入](../../apps/desktop/src-tauri/src/session.rs#L317)                                              |
| C4、F9、F10                 | **部分。** 七个事件名、脚本结果解释和状态文案已接，实际产品只有审批请求触发。Claude 按事件区别裁决的完整生命周期未验收。[脚本结果](../../crates/runtime/src/hooks.rs#L175) · [现有调用点](../../apps/desktop/src/features/conversation/ui/interaction-card.tsx#L200)                                                    |
| C5、C6、F24                 | **未接对应方案。** 本地 PTY 与工作区文件边界已存在。Hermes 的可切换执行后端、懒安装工具策略、E2B 类隔离执行尚未成为 Minds 控件或宿主能力。[终端](../../crates/terminal/src/lib.rs)                                                                                                                                      |
| C7、F16、F17                | **未接。** 缺 Aider/SWE-agent 的改后检查、Serena 式符号编辑和 ast-grep 式结构化改写入口。                                                                                                                                                                                                                               |
| C8、F38                     | **尚无对应产品入口。** 当前主要是桌面进程内的 Tauri IPC，T3 式本地服务、配对与多端访问没有接线。                                                                                                                                                                                                                        |
| C9、C11                     | **底层有对应实践。** OMP 子进程和 Rust 事件泵是常驻载体，协议按结构化帧通过官方客户端。DSH Pilot 的专用常驻桌面操作 worker 未接。[事件泵](../../crates/runtime/src/pump.rs)                                                                                                                                             |
| C10、F15                    | **部分。** 监督器崩溃后重连，界面能请求停止。写入、审批、启动、工具等待点还没有统一的命令完成与取消契约。[重连](../../apps/desktop/src-tauri/src/session.rs#L353)                                                                                                                                                       |
| C12、C13、F7、F36           | **部分基建。** 有 OMP 版本锁、二进制校验、Agent 发现。缺 T3/ZCode 式扩展安装目录与注册表、宿主插件兼容矩阵、双重 semver 检验及加载冒烟。[运行时下载](../../apps/desktop/src-tauri/src/commands/runtime_download.rs) · [锁](../../runtime.lock)                                                                          |
| D2、E4、E13                 | **未接。** WorkBuddy 计划文件、Ouroboros 规格、独立验收与预算没有形成可执行的项目任务对象。现有分支树和用量统计可做输入。                                                                                                                                                                                               |
| D3、D4                      | **部分。** 用量页有缓存读取、写入和成本数据。没有 Claude/Manus/ZCode 的缓存 miss 归因、压缩节点账本和每次上下文变化证据。[图表](../../apps/desktop/src/features/conversation/ui/usage-panel.tsx#L42)                                                                                                                    |
| D5                          | **部分。** 会话读取和快照保留符合迁移方向。MCP 编辑和 Skills/Agents 启停仍可能丢配置，详见本轮数据审查。[数据问题](08-minds-audit.md#首先修复的授权与数据问题)                                                                                                                                                          |
| E1、F29                     | **OMP 提供一部分。** 子代理状态可以显示，Minds 没有 OpenAI Agents 式统一的 agents-as-tools/handoff 编排层。[子代理面板](../../apps/desktop/src/features/conversation/ui/subagent-panel.tsx)                                                                                                                             |
| E2、E3、F41                 | **未接。** Codex/OMP 跨 Harness、T3 多模型 worktree 对照、ORCA/PASEO coordinator/worker 没有产品路径。当前 Git 面板与子代理展示各自独立。                                                                                                                                                                               |
| E5、E17、F34、F39           | **未接。** Tauri 命令供本机桌面消费。多端同会话、Taskboard 三消费方、Chat 与 TUI 的交接没有贯通；现有 lease 探测只在部分接管路径使用。[预热接管](../../apps/desktop/src-tauri/src/commands/session.rs#L184)                                                                                                             |
| E6、F30                     | **部分。** 审批含工具、路径和置信度。缺覆盖所有批准选项的宿主裁决，也没有独立的模型输出 guardrail 层。[审批分类](../../crates/runtime-omp/src/approval.rs#L99)                                                                                                                                                          |
| E7                          | **部分。** 已发现版本、协商协议、导出本地日志。检测结果和实际会话可发送仍是两套状态。[状态点](../../apps/desktop/src/components/runtime-status-dot.tsx)                                                                                                                                                                 |
| E8                          | **部分。** 会话索引、分叉和树导航已接，分页、回卷、压缩、注入的桌面工作流没有形成同一条操作路径。[会话迁移清单](../process/migration-plan.md#L103)                                                                                                                                                                      |
| E9、E12                     | **已接事件与增量，恢复部分。** 适配器已有 `messageUpdates: delta` 请求，前端已消费 typed patches。实时流的首批快照、重连及代次归属仍需修。[增量协商](../../crates/runtime-omp/src/lib.rs#L520)                                                                                                                          |
| E10、E11、F20               | **部分。** 已有固定审批、问询、表单、编辑器等领域控件。A2UI/CopilotKit 的可声明组件、前端工具调用及 MCP Apps iframe 隔离没有接入。                                                                                                                                                                                      |
| E14、F21、F22、F32          | **未接。** Mastra/LangGraph 等图式控制、Temporal/DBOS 式持久执行、跨重启的审批等待和 FlowGram 工作流画布都还在研究。                                                                                                                                                                                                    |
| E15、F31、F40               | **未接。** ego-lite/ORCA 的并行浏览器、显式借用标签页、点选 DOM 获取设计上下文没有工作台入口。                                                                                                                                                                                                                          |
| E16、F27                    | **已用于取舍。** 比对文档明确原样、移植与舍弃，也有第三方声明。后续直接使用代码仍需逐项核对许可证与版本。[登记](../../THIRD-PARTY-NOTICES.md)                                                                                                                                                                           |
| E18、F33、F35               | **未接。** T3 的 ACP 二号 Runtime 及驻留 Agent 生命周期未实现。当前桌面分派只有 OMP 和合成脚本。[分派](../../apps/desktop/src/bridge/runtime-port.ts#L160)                                                                                                                                                              |
| F1、F2、F8、F11、F28        | **未接 Minds 插件平台。** ZCode manifest、共享 JS 宿主、命令工具白名单和插件自检未统一实现。可先用 OMP 的正式扩展入口验证单个机制。                                                                                                                                                                                     |
| F3、F19                     | **部分。** 可发现和启停已有 Agent Skills。Skill 自动生产、审阅、整理与预算校验没有接通。[技能读取](../../crates/runtime-omp/src/skills.rs)                                                                                                                                                                              |
| F4、F5                      | **未接。** WorkBuddy/Hermes 的人设文件、按场景加载能力和当前场景标识还缺产品入口。                                                                                                                                                                                                                                      |
| F6                          | **已接基础。** token、对比度和架构门禁已运行。原生标题栏、右键、五态与端到端可用性还需要安装版验收。[设计门禁](../../scripts/design-lint-app.mjs)                                                                                                                                                                       |
| F12、F13、F14               | **未接对应方案。** DSH Pilot 的 DPI 与交付尺寸契约、截图去重、风险前置和 dryRun 未成为 Minds 的自动化运行面。                                                                                                                                                                                                           |
| F18、F23、F25、F26          | **分项核对。** Composio 式带凭据工具会话、OTel span 链路、三层搜索分发未接。仓库已有索引、架构与参考文档，普通用户的故障引导仍以 README、向导和诊断为主。[文档入口](../README.md)                                                                                                                                       |

### 把自研 dsh-workflow-boost 接给 OMP

参照原插件的 15 个模块，复用可脱离宿主运行的核心逻辑。当前官方 OMP 19.4.6 的 CLI 支持项目 Skill、显式加载 `--extension` 和每次运行的 `--config`。已装的 CLI 实测能通过 `--mode rpc-ui` 握手和发送。接入先用显式、项目级能力，配置和证据归 Minds 所有。每个扩展 hook 的参数和可修改范围须在锁定版本上跑契约测试。[自研模块底稿](06-harness-mechanics/dsh-workflow-boost.md#13-15-个模块132) · [官方集成决定](../process/adr/0001-integrate-omp-via-official-rpc.md)

| 模块             | 今天的位置                     | 建议接法                                                                                                                                                                    |
| ---------------- | ------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `goalGate`       | 缺独立验收记录                 | 先做一张项目任务卡，记录目标、范围、验证命令和执行结果。由宿主根据实际验证结果显示“已验证”。                                                                                |
| `editCheck`      | 有文件、Git 和 PTY，缺改后回路 | 从项目预设复用已有的 lint/test。先在查看 Diff 后显式执行，后续再接受控的写后事件。                                                                                          |
| `reviewGate`     | 有 Diff，无确定性检查回执      | 在已授权的任务范围检查冲突标记、调试残留和意外扩大改动。结果写回任务卡。                                                                                                    |
| `checkpoint`     | 编辑器保存快照部分可用         | 先修工作区归属。Agent 更改用明确的任务基线和 Diff，确认官方前置工具事件可覆盖时再加逐文件写前备份。                                                                         |
| `focusChain`     | 有会话与工具状态，缺目标快照   | 任务建立时写验收清单，遇到步骤完成或阻塞再追加变更或提醒。                                                                                                                  |
| `duplicateGuard` | 五模式检测已接提示             | 复用 Rust detector。为真录帧补分组和重复结果数据，首版让用户从提示直接停或修改指令。                                                                                        |
| `turnGuard`      | 有停止与用量，缺任务预算       | 宿主记录已用步骤、时间和 token。达到用户预算后经正常中止流程收尾并保留剩余步骤。                                                                                            |
| `repoMap`        | 无符号图                       | 先用已有项目符号工具或自研纯排序核做显式“定位相关文件”。以变更文件和符号图增量排序、只返回带路径证据的 Top-K，设 token 上限。与 `rg` 基线对照命中率、少读多少文件和总耗时。 |
| `cacheReport`    | 已有实际消耗总量               | 追加可观测的压缩、恢复、切模型边界。只有证据充分时才把 miss 归因，未知值保留“未知”。                                                                                        |
| `microcompact`   | 仍由 OMP 管理压缩              | 先展示现有压缩结果和边界。条件同时满足“旧工具结果明显挤占预算”及“有可回查原文”时再试独立扩展。                                                                              |
| `handoffNotes`   | 无压缩前后交接笔记             | 由任务卡生成目标、验证结果和剩余步骤，确认压缩事件后按需追加一次。                                                                                                          |
| `memoryLint`     | 能读工作区规则，无检查动作     | 做只读 Skill，报告重复、冲突和过期路径，变更作为候选 Diff 交给用户。                                                                                                        |
| `hookBus`        | 只有审批真正触发               | 改成宿主直接发有身份的事件，逐项标注已接通和可拦截的阶段。                                                                                                                  |
| `skillPack`      | 发现、启停已接                 | 用标准 Skill 薄封装 verify、checkpoint、repomap 的已授权入口，正文按需载入。                                                                                                |
| `stylePack`      | 主题切换存在，输出风格机制缺失 | 输出风格作为新任务设定或显式指令，保持会话前缀稳定。                                                                                                                        |

第一项差异化功能建议为「修改 → 查看 Diff → 运行验证 → 查看结果或恢复」，用 `goalGate`、`editCheck`、`reviewGate` 和现有快照完成一条路径。等首次会话与项目归属可靠后再上线。Repo Map 和可追溯缓存账本可以随后用实际任务比较收益。时序编排、多 Runtime 与记忆服务各自有新的存储、授权和恢复成本，待核心路径经过试用再决策。

### 后续提交中的机制增量

以 `main@44a1f6a` 为增量基线。工作区快照已校验归属，Git 已接放弃前快照，审批规则和 `PermissionRequest` 钩子已由宿主复核，`acb2526` 增加项目预设检查与真实退出码。放弃前快照写入的失败路径、其他钩子事件，以及实际 OMP 工具写入前的通用 checkpoint 仍待处理。[增量复审](08-minds-audit.md#2026-12-09-提交增量与发布复审)

| 机制         | 当前可复用的入口                             | 下一步的可验收结果                                                                                           |
| ------------ | -------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `goalGate`   | 项目绑定和会话状态。                         | 同一张任务结果卡记录目标、项目、变更范围和验收条件，任何「已验证」状态关联对应的受检版本。                   |
| `editCheck`  | 工作区的项目预设检查、失败输出和真实退出码。 | 在任务的 Diff 旁运行对应 lint 或 test。结果归属到本次任务和文件版本，后续改动使旧结果过期。                  |
| `reviewGate` | Git Diff、工作区范围和恢复快照。             | 运行明确的项目规则，报告冲突标记、调试残留和范围外改动。结果带相对路径和可操作入口，恢复从同一张任务卡发起。 |

这条路径可以复用 Minds 宿主已有的 Git、检查和快照能力，通过官方 RPC、CLI 或明确启用的项目扩展与 OMP 对接。Repo Map 仍缺符号图、预算和运行入口。它适合随后和 `rg` 对照相同任务的定位命中、文件读取数和总耗时。多 Runtime、自动化编排、场景人设与记忆分层继续沿迁移计划推进。[迁移计划](../process/migration-plan.md#7-phase-5--自动化与多-runtime)
