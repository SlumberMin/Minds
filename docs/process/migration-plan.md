# 迁移计划

> 状态：Phase 0–4 已落地并随 v0.1.x 发布；Phase 5 工作流编排部分落地（配方/管道界面与网关执行），第二 Runtime 仅合成偏移适配器验证（`crates/runtime-synthetic`），真实第二 Runtime 未接。下文为原始计划，阶段勾选以工作日志与代码现状为准。
> 依据：[三项目对照](../research/04-comparison-and-reuse.md)、[技术债务与风险](../research/05-tech-debt-and-risks.md)、[架构总览](../architecture/README.md)。

## 0. 原则

1. **渐进式**：每个阶段结束时，应用都可运行、可演示。
2. **先接通，再搬运**：先用官方接口搭出纵向切片，再逐模块搬入参考项目的成熟逻辑。
3. **测试随行**：搬一个模块，连同它的测试一起搬；行为移植时，把原测试的场景改写为目标语言的测试。
4. **不 patch OMP**：遇到官方接口覆盖不了的需求，先评估取舍，再考虑向上游贡献，最后才讨论其他方案。
5. **平台顺序**：Windows 优先（当前开发环境），每阶段末在 macOS 上验证，Linux 在 Phase 3 后跟进。

## 1. 阶段总览

| 阶段  | 名称               | 一句话目标                                         | 关键产出                                       |
| ----- | ------------------ | -------------------------------------------------- | ---------------------------------------------- |
| **0** | 奠基               | 仓库、规范、骨架、设计 token 落地，工具链跑通      | Tauri 应用可启动；`check:all` 全绿             |
| **1** | Runtime 脊柱       | 一个真实会话跑通"发问 → 流式回答 → 中止"           | OMP 适配器、监督器、Runtime 契约、最小对话视图 |
| **2** | 会话与交互         | 会话可列出、切换、分叉；审批 / 提问 / 表单可回答   | 会话索引、会话 UI、交互队列                    |
| **3** | 工作台             | 工作区、文件、编辑器、终端、Git / Worktree         | 工作区注册表、Monaco、xterm + Rust PTY         |
| **4** | 管理面             | 模型、Provider、MCP、Skills、Agent、权限可视化可管 | 配置模块 + 管理页面                            |
| **5** | 自动化与多 Runtime | 工作流编排；第二个 Runtime 适配器                  | 工作流引擎、适配器扩展点验证                   |

## 2. Phase 0 · 奠基（本次已完成）

- [x] 三项目研究与核实，结论入库 `docs/research/`
- [x] 目录分类规范、工程规范、Git 规范
- [x] Tauri 2 + React + TypeScript + Vite + Bun + Tailwind 骨架
- [x] 设计 token、Light / Dark / System 主题切换、Glass 基础样式
- [x] Rust workspace：`crates/runtime` 的 Runtime 发现（`omp` 定位与版本识别）
- [x] 质量门禁：typecheck / lint / test / cargo check

## 3. Phase 1 · Runtime 脊柱

> 2026-12-07 修订：开发机尚未安装 OMP，且项目目标改为公开发布。Phase 1 拆为两条并行线：
> **线 A 不依赖 OMP**，先用合成 Runtime 把契约、监督器、UI 全链路跑通；**线 B 接入真实 OMP**。
> 两条线共用同一套契约测试，真适配器上线时必须与合成适配器产出同样的领域事件序列。
> 关键实现思路见 [实现要点](../architecture/implementation-notes.md)。

### 3.1 线 A · 契约与合成 Runtime（无需 OMP，立即开始）

> 2026-12-07：A1–A10 全部完成，见 [工作日志](work-log.md)。线 A 退出标准待逐条勾验（见 §3.3）。

| #   | 任务                                                                     | 来源                                                               | 说明                                                                                              |
| --- | ------------------------------------------------------------------------ | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| A1  | ✅ 创建 `packages/runtime-contract`：领域类型 + `RuntimePort` + 边界校验 | 新写；[runtime-adapter](../architecture/runtime-adapter.md) §4     | 已落地；校验按关注点拆为四个模块，失败带 JSON 路径                                                |
| A2  | ✅ 事件剧本格式（JSON 时间线）与回放器                                   | 新写；[runtime-adapter](../architecture/runtime-adapter.md) §3.6   | 剧本在 `packages/runtime-contract/fixtures/`，TS 与 Rust 共用                                     |
| A3  | ✅ `crates/runtime`：`RuntimeAdapter` trait、监督器、事件泵（含背压）    | 移植 omp GUI `sidecar.ts` / `sidecar-pool.ts` / `event-batcher.ts` | 39 个单测：崩溃退避、generation、槽位占用、背压合并                                               |
| A4  | ✅ `crates/runtime-synthetic`：实现 `RuntimeAdapter` 的合成适配器        | 移植 omp GUI `e2e/sidecar-fixture.ts` 思路                         | 可注入崩溃、慢消费者、未知事件；7 个契约测试                                                      |
| A5  | ✅ Tauri 侧：会话槽位管理、类型化命令、合批事件                          | 新写                                                               | `session.rs` + `commands/session.rs` + `bridge/runtime-port.ts`                                   |
| A6  | ✅ 最小对话视图：输入区、流式消息、工具调用占位、中止                    | 新写；[设计总纲](../design/README.md) §12                          | 五种状态全覆盖；浏览器实测跑通完整一轮                                                            |
| A7  | ✅ 交互卡片原型：审批 / 提问 / 表单                                      | 参考 OMP Studio `InteractionDeck.tsx`                              | 六类全部可作答；提交状态纯模块化，防重复提交与失败重试；`interactions.json` 覆盖全变体            |
| A8  | ✅ 流式 Markdown                                                         | 移植 omp GUI `streaming-markdown.ts`                               | 稳定块 + 尾块；不引入第三方解析器（见 §3.1 说明）                                                 |
| A9  | ✅ 首次启动向导骨架                                                      | 风险 R6；[ADR-0007](adr/0007-public-release-scope.md)              | 四步状态机 17 个单测；托管下载按 R2 如实报未实现，重试回到安装步；`?runtime=missing` 演示未装路径 |
| A10 | ✅ design lint 接入 CI                                                   | [07](../research/07-mechanisms-to-adopt.md) F6                     | 改查真实样式表（此前只查空 HTML）；新增 token 漂移检查，已修 8 处 `--sidebar-*` 漏记              |

### 3.1.1 A8 的取舍（2026-12-07）

计划原本要在"移植 omp GUI 的 `streaming-markdown.ts`"与"引入 Streamdown"之间做对比后择一。
实际没有做基准对比，理由是**对比的前提不成立**：Streamdown 是完整 CommonMark 渲染器，
而对话流需要的子集（段落、标题、围栏代码、扁平列表、管道表格、行内强调 / 链接）自己的
解析器只有约 300 行、零依赖、可单测，且流式的关键不在解析速度而在**不重复解析稳定前缀**。
引入依赖会把可控的 300 行换成不可控的第三方流式行为。若日后出现解析器覆盖不了的真实需求
（嵌套列表、图片、脚注），再评估引入，届时以实际用例做基准。

已记录的能力边界（实现与本文件的注释一致）：不支持引用块、嵌套列表、图片、原始 HTML、
reference link、setext 标题；公式只作为等宽源码展示，不做排版。

### 3.2 线 B · 接入真实 OMP

**前置条件**

- 安装 OMP Runtime：`irm https://omp.sh/install.ps1 | iex`（Windows）或 `bun install -g @oh-my-pi/pi-coding-agent`
- 在 OMP 中配置至少一个可用的模型 Provider（`omp setup`）
- 确认目标 OMP 版本（建议锁定 19.4.6，与 vendored 客户端成对）

| #   | 任务                                                | 来源                                           | 说明                                                                |
| --- | --------------------------------------------------- | ---------------------------------------------- | ------------------------------------------------------------------- |
| B1  | ✅ vendoring `omp-rpc`                              | OMP `sdk/rust/omp-rpc`                         | `src/` 与上游逐字节一致；仅 manifest 改动（见 THIRD-PARTY-NOTICES） |
| B2  | ✅ 版本锁文件 `runtime.lock` + `check:runtime-lock` | 风险 R3 / R4                                   | 校验版本、许可证与 `src/` 哈希；已实测会因一个字节的改动而失败      |
| B3  | ✅ `crates/runtime-omp`：启动、事件流、命令         | OMP `docs/rpc.md`                              | 用 `--mode rpc-ui`（`rpc` 不发审批帧）；参数拒绝名单有测试          |
| B4  | ✅ 全部 UI 请求类型处理器                           | OMP `docs/rpc.md` §Extension UI                | 13 个测试；未识别/取消类请求回 cancel 并上报（风险 R7）             |
| B5  | ✅ 审批分类单点模块 + 二次关联 + 置信度             | 移植 omp GUI `approval-prompt.ts`；07 E6       | 15 个测试；前缀改变即降级为普通 select，不崩（风险 R2）             |
| B6  | 录制器：把真实会话经适配器归一后的领域事件存成剧本  | 新写                                           | 真实行为反哺线 A 的剧本库                                           |
| B7  | ✅ 录制帧契约测试                                   | 新写                                           | 13 个测试用真实协议形状驱动翻译层；OMP 改帧时首先失败               |
| B8  | ✅ 会话索引只读版                                   | 移植 omp GUI `session-index.ts`；风险 R1       | 11 个测试；增量扫描、坏行计数、根目录缺失不报错（风险 R1）          |
| B9  | 本地接口默认鉴权（若 Phase 1 引入任何回环端口）     | [07](../research/07-mechanisms-to-adopt.md) C8 | 参考 Qwen daemon 的反面教训：回环也要 token                         |

**退出标准**（2026-12-07 逐条核对）

| 标准                                                    | 状态    | 证据                                                                                                     |
| ------------------------------------------------------- | ------- | -------------------------------------------------------------------------------------------------------- |
| 合成剧本下对话/流式/工具/审批/中止/崩溃恢复有自动化测试 | ✅      | 合成 3+7 个测试；崩溃重启有专门用例                                                                      |
| 真实 Provider 下完成一轮对话：流式、工具可见、可中止    | ✅      | `live_omp` 2 个 + `live_abort` 1 个，均对真实 OMP 19.4.6 跑通                                            |
| 未安装 OMP 的机器上向导能引导到可用状态                 | ⚠️ 部分 | 检测、安装引导、Provider 引导、审批模式均可演示（`?runtime=missing`）；**托管下载未实现**（发布清单 R2） |
| 关闭窗口 / 杀掉 Runtime 后不崩溃并恢复                  | ✅      | 监督器重启 + 通知；`a_crashing_runtime_is_restarted_and_reported`                                        |
| 运行期间不写 `~/.omp`                                   | ✅      | 会话索引只读；设置留在 Minds 自己的存储                                                                  |
| `check:all` 全绿；契约测试通过                          | ✅      | 169 前端 + 122 Rust                                                                                      |

> 唯一的缺口是托管下载，属于发布清单而不阻塞线 B 的其余部分。

## 4. Phase 2 · 会话与交互

**任务**

| #    | 任务                                                               | 来源                                                                                  |
| ---- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| 2.1  | ✅ 会话索引完整版（文件监听 + mtime/size 缓存）                    | 移植 omp GUI `session-index.ts` / `session-cache.ts`；对应风险 R1                     |
| 2.2  | ✅ 切换、分叉、分支导航、重命名（UI 已验证）                       | OMP RPC `switch_session` / `fork` / `navigate_tree`                                   |
| 2.3  | ✅ 会话列表与分支树 UI                                             | 搬运 omp GUI `session-tree.ts`                                                        |
| 2.4  | ✅ 历史消息分页加载（vendored 客户端 v2 下走 `get_messages_page`） | OMP RPC `get_messages_page`                                                           |
| 2.5  | ✅ 交互队列 UI：审批 / 提问 / 表单卡片排队显示                     | 参考 OMP Studio `InteractionDeck.tsx`                                                 |
| 2.6  | ✅ 审批模式选择（向导 + 设置）与顶栏常驻徽标                       | 对应风险 R6                                                                           |
| 2.7  | ✅ 预热进程、`get_session_lease` 并存保护                          | OMP RPC；omp GUI `sidecar.ts`                                                         |
| 2.8  | ✅ 子代理订阅与展示                                                | OMP RPC `set_subagent_subscription`                                                   |
| 2.9  | ✅ 架构边界 lint、文件行数门禁                                     | 债务 A3 / A4 / D1 / D3                                                                |
| 2.10 | ✅ i18n 接缝（单语言，`t()` 查表）                                 | 债务 A2                                                                               |
| 2.11 | ✅ 用量面板：token / 成本 / 缓存命中                               | [07](../research/07-mechanisms-to-adopt.md) B6 / D3                                   |
| 2.12 | ✅ 卡死检测（五模式）                                              | [07](../research/07-mechanisms-to-adopt.md) C3（OpenHands 五模式）                    |
| 2.13 | ✅ 会话全文检索（扫描，8 ms）                                      | [07](../research/07-mechanisms-to-adopt.md) B5（Hermes 做法）                         |
| 2.14 | ✅ 命令面板（Ctrl/Cmd+K）作为主入口                                | [设计总纲](../design/README.md) §12；搬运 omp GUI `command-registry.ts` / `keymap.ts` |

**退出标准**：可以只用键盘完成"新建会话 → 对话 → 处理审批 → 切换到旧会话 → 从中间分叉"。

## 5. Phase 3 · 工作台

| #    | 任务                                                                            | 来源                                              |
| ---- | ------------------------------------------------------------------------------- | ------------------------------------------------- |
| 3.1  | ✅ 工作区注册表（无路径 read model）                                            | 借鉴 OMP Studio `workspace-registry.ts`           |
| 3.2  | ✅ 文件树与文件查看                                                             | 新写                                              |
| 3.3  | ✅ Monaco Editor（可编辑 + 保存；差异按 git 统一格式展示，见 diff-view）        | 目标栈                                            |
| 3.4  | ✅ 终端：xterm.js + Rust PTY                                                    | 目标栈；进程树收敛参考 `windows-job-object.ts`    |
| 3.5  | ✅ Git 暂存/取消暂存/提交/放弃改动（先快照可恢复）/切换本地分支（有改动时拒绝） | OMP `omp worktree`；参考 OMP Studio `git-service` |
| 3.6  | ✅ Tauri 窗口材质（Mica 实测）+ Glass 降级                                      | 目标栈；对应风险 C3                               |
| 3.7  | ✅ 文件级 checkpoint / undo                                                     | [07](../research/07-mechanisms-to-adopt.md) D1    |
| 3.8  | 人设与记忆分层（SOUL / IDENTITY / USER / MEMORY）                               | [07](../research/07-mechanisms-to-adopt.md) F4    |
| 3.9  | 场景入口（按场景切换人设与工具集）                                              | [07](../research/07-mechanisms-to-adopt.md) F5    |
| 3.10 | 工具共享宿主（JS/命令执行面 + 领域 bridge）                                     | [07](../research/07-mechanisms-to-adopt.md) F2    |

## 6. Phase 4 · 管理面

> 2026-12-07 修订：首个公开版本只需 4.1 / 4.2 / 4.6（设置、Provider 与模型、权限可视化），其余条目发布后迭代。见 [ADR-0007](adr/0007-public-release-scope.md)。

| #    | 任务                                                              | 来源                                                                          |
| ---- | ----------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| 4.1  | ✅ 设置：读写走 `omp config`                                      | OMP CLI                                                                       |
| 4.2  | ✅ Provider 与模型：顶栏选择器 + 会话级切换已接入                 | OMP RPC + 模型目录；由 `model_changed` 事件确认切换结果                       |
| 4.3  | ✅ MCP 服务器管理（用户级，设置页已接入）                         | `~/.omp/agent/mcp.json`，合并式写入保留未知字段；风险 R8                      |
| 4.4  | ✅ Skills 管理：发现 + 启停（设置页已接入）                       | OMP `omp skill list --json` + `omp config set`，真实 OMP 探针已过             |
| 4.5  | ✅ Agent 管理：文件定义发现 + 启停（设置页已接入）                | 用户/项目 `*.md` + `task.disabledAgents`，真实 OMP 探针已过                   |
| 4.6  | ✅ 工具权限策略可视化                                             | OMP `approval-mode.md`                                                        |
| 4.7  | ✅ 用量图表：单色构成条 + 每回合趋势（对话面板）                  | 逐回合 `UsageReport` 累积 + CSS 图案；未接 RPC、未引 ECharts，理由见 work-log |
| 4.8  | ✅ 路径级三态规则表（模型 + 设置页 + 持久化 + 标注 + 批准项强制） | [07](../research/07-mechanisms-to-adopt.md) C1（WorkBuddy 做法）              |
| 4.9  | ✅ 生命周期 hooks（事件 → 脚本 → JSON 裁决；command 类型 7 事件） | [07](../research/07-mechanisms-to-adopt.md) C4 / F9 / F10                     |
| 4.10 | 技能渐进披露与技能自生产                                          | [07](../research/07-mechanisms-to-adopt.md) A1 / A4 / F3                      |

## 7. Phase 5 · 自动化与多 Runtime

- 工作流编排（参考 OMP Studio 画布、omp GUI scheduler）；
- 实现第二个 Runtime 适配器，验证抽象层没有泄漏 OMP 假设；
- 自动更新的灰度通道与回滚。

> 打包、签名、Runtime 托管下载已前移到 §7.1 发布清单，不再等到 Phase 5。

### 7.1 首个公开版本发布清单

最小发布闭环 = Phase 1 + Phase 2 + Phase 3（3.1–3.6）+ Phase 4（4.1 / 4.2 / 4.6）+ 下列条目：

| #   | 条目                                                  | 说明                                                               |
| --- | ----------------------------------------------------- | ------------------------------------------------------------------ |
| R1  | Windows 代码签名（OV 或 EV 证书）、macOS 公证         | 未签名的安装包会被 SmartScreen / Gatekeeper 拦截；证书流程提前启动 |
| R2  | ✅ Runtime 托管下载（官方构建服务 + SHA-256 校验）    | 见 [ADR-0004](adr/0004-runtime-acquisition.md) 2026-12-07 修订     |
| R3  | ✅ GitHub Releases 发布流程（tag 触发，三平台，草稿） | 更新包与安装包同一签名链                                           |
| R4  | ✅ 隐私与数据边界声明（README + 向导，逐条核对代码）  | README 与首次启动向导都要出现                                      |
| R5  | ✅ 本地日志 + 诊断包导出（无遥测）                    | 若加遥测必须显式同意                                               |
| R6  | ✅ 三平台 `tauri build` 冒烟 job                      | 签名、打包问题提前暴露                                             |
| R7  | ◐ 最小尺寸/溢出已验收（高 DPI、多显示器、键盘待做）   | 见 [设计总纲](../design/README.md) §12                             |

## 8. 验证矩阵

| 检查             | 命令                   | 时机                                               |
| ---------------- | ---------------------- | -------------------------------------------------- |
| 类型             | `bun run typecheck`    | 每次提交                                           |
| Lint / Format    | `bun run lint`         | 每次提交（pre-commit 自动修复）                    |
| 前端单测         | `bun run test`         | 每次提交                                           |
| Rust 格式与 lint | `bun run check:rust`   | 每次提交                                           |
| Rust 单测        | `bun run test:rust`    | 每次提交                                           |
| 协议契约测试     | Phase 1 起加入         | Runtime 版本变动、每次发布前                       |
| 设计门禁         | `bun run check:design` | 每次提交（A10 起进 CI）：样式表裸色值 + token 漂移 |
| 版本锁一致性     | Phase 1（B2）起加入    | 每次提交                                           |
| 全量             | `bun run check:all`    | 合并前                                             |

## 9. 回滚策略

- 每个阶段在独立分支推进，阶段内按任务小步提交；
- vendored 客户端与 Runtime 版本成对锁定，升级失败则整对回退；
- 适配器内部变更不影响领域类型；领域类型变更必须走 ADR。
