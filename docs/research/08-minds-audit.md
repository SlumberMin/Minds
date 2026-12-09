# Minds 中期审查报告

> 日期：2026-12-07
> 范围：性能、UI、OMP 功能对齐、待接入项
> 方法：读取进度文档与架构/设计 ADR，逐项对照实际代码与前端接线；只列有代码或文档行号支撑的结论。

当前版本的发布判断、复现结果和验收建议见 [2026-12-09 全项目设计复审](#2026-12-09-全项目设计复审)。前六节保留 12 月 7 日的审查与当时的处理记录。

后续使用 MSI 内的程序和真实 OMP 复现了首次连接故障，见 [2026-12-09 安装版与发布路径复审](#2026-12-09-安装版与发布路径复审)。原生界面和早期机制清单也各有逐项复核。

## 结论摘要

**"100 倍"和"和 OMP 一样全"这两个目标，一个已经部分实现但方式被误解，一个方向本身就是错的。**

- 速度：百倍级提升已经发生过，靠的是换方法（读文件代替起 Node、预热进程、扫描代替索引），不是微优化。剩余可修的是四处具体缺陷。
- UI：设计规范完整且质量高，但组件落地有明显缺口。"好看 100 倍"不可量化；真正能提升的是动效、响应式、材质层次、信息密度。
- 功能：OMP 的工具/LSP/DAP/Provider 是 Runtime 内部能力，驱动它就自动拥有，UI 层重造是错的。真正缺的是宿主侧可驱动的 RPC 能力和发布闭环接线。

---

## 一、速度：百倍级已经发生过

### 1.1 已实测路径

| 路径                                                      | 证据                               | 倍数   |
| --------------------------------------------------------- | ---------------------------------- | ------ |
| 设置页读取 750 ms → 0.09 ms（读文件代替起 Node）          | `docs/process/work-log.md:95-108`  | ~8000× |
| 切会话 1.13–1.26 s → 13 ms（预热进程 + `switch_session`） | `docs/process/work-log.md:120-129` | ~87×   |
| 全文检索 72 KB / 2 ms（扫描代替 FTS 索引）                | `docs/process/work-log.md:50-59`   | 已足够 |

### 1.2 剩余可修的真实缺陷

| 问题                                                                                       | 证据                                                                                                                                     | 结论                                                                               |
| ------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 历史回放中每个工具调用全表扫描找结果，O(n²)                                                | `crates/runtime-omp/src/history.rs:101,131-143`                                                                                          | 建 `call_id → ToolResult` 哈希映射，一次遍历                                       |
| `SessionIndex` 缓存永远冷：四个 Tauri 命令各自 `SessionIndex::new()`，每次全量重读会话目录 | `apps/desktop/src-tauri/src/commands/session.rs:227,427,464,507`；`crates/runtime-omp/src/session_index.rs:98-109`                       | 索引提升为应用状态单例（和 `WorkspaceRegistry` 一样 `manage`），当前最大的重复劳动 |
| 消息列表无虚拟化，长会话全量渲染                                                           | `apps/desktop/src/features/conversation/ui/conversation-view.tsx:199-205`；`docs/architecture/implementation-notes.md:66` 自己要求虚拟化 | 未落地                                                                             |
| 每个流式事件都 `set()` 整个 state，触发全列表重渲染                                        | `apps/desktop/src/features/conversation/model/conversation-store.ts:112-114`                                                             | 16 ms 合批缓解了，复杂度仍是 O(消息数)                                             |

---

## 二、UI：规范完整，落地有缺口

设计规范（`docs/design/README.md`）质量高，组件代码与规范之间存在可核对的差距：

| 规范要求                                    | 实际                                        | 证据                                                                                                   |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| 动效用 Motion                               | 依赖里没有 Motion，只有 CSS `animate-pulse` | `docs/design/README.md:123` vs `package.json:32-44`                                                    |
| 四栏布局 + 交互队列滑出面板                 | 实际三栏，交互卡内联在对话底部              | `docs/design/README.md:160-176` vs `apps/desktop/src/App.tsx:172-295`、`conversation-view.tsx:209-214` |
| 1440/1200/960 响应式断点                    | 前端完全没有 `@media`                       | `docs/design/README.md:180-185`                                                                        |
| 玻璃折射层 + glassTier 性能降级             | 未实现                                      | `docs/architecture/implementation-notes.md:25-40`                                                      |
| 首页（最近会话/快捷动作）/ 顶栏显示当前模型 | 启动直接开新会话；顶栏无模型                | `docs/design/README.md:187-189` vs `App.tsx:118-121,176-190`                                           |
| 工具调用"一行含工具名+目标+耗时"            | 只有工具名+状态+exit code                   | `docs/design/README.md:203` vs `message-item.tsx:110-128`                                              |

**边界说明**：ADR-0007 明确选了单色、拒绝强调色（`docs/process/adr/0007-public-release-scope.md`），视觉上限已被品牌决策框住。真正能提升的是**动效、响应式、材质层次、信息密度**这四项，不是加颜色。

---

## 三、功能对齐 OMP：目标是"接通 RPC"，不是重造能力

OMP 的 31 个工具、14 个 LSP 操作、28 个 DAP 操作、60+ Provider 是 **Runtime 内部能力**（`docs/research/01-oh-my-pi-runtime.md:14`），Minds 驱动它就自动拥有。UI 层重做是错的。

真正缺的是**宿主侧可驱动能力**：

| 未接的 RPC 能力                                                           | 影响                                                 | 证据                                                                            |
| ------------------------------------------------------------------------- | ---------------------------------------------------- | ------------------------------------------------------------------------------- |
| `set_event_filter {messageUpdates:"delta"}`                               | 长会话全量重发消息，二次方流量                       | `docs/research/01-oh-my-pi-runtime.md:87`；grep 确认仅存在于 vendored 客户端    |
| `get_session_lease`                                                       | 与终端 omp 可能同时 attach 同一会话（计划 2.7 未做） | `docs/research/01-oh-my-pi-runtime.md:88`、`docs/process/migration-plan.md:115` |
| `login` / `get_login_providers` / `logout`                                | 向导只能填 key，OAuth 登录走不完                     | `docs/research/01-oh-my-pi-runtime.md:78`，`wizard-store.ts:148`                |
| `btw` / `predict_word` / `compact` / `clear_context` / `export_html`      | 侧问、补全、压缩、导出全无 UI                        | `docs/research/01-oh-my-pi-runtime.md:74-79`                                    |
| `set_host_tools` / `set_host_uri_schemes`                                 | 前端工具与 URI 通道未用                              | vendor 支持，适配器未调用                                                       |
| 图片附件                                                                  | 显式拒绝                                             | `crates/runtime-omp/src/lib.rs:780-786`                                         |
| slash 命令菜单                                                            | 帧被静默丢弃                                         | `crates/runtime-omp/src/lib.rs:574-579`                                         |
| MCP / Skills / Agent 管理、权限三态、hooks、人设记忆、Git 写、Diff Editor | 计划 3.3/3.5/3.8-3.10、4.3-4.5/4.8-4.10 全空         | `docs/process/migration-plan.md:126-157`                                        |

**能力位与实现不一致**：`RuntimeDescriptor` 声明 `subagents: false`（`lib.rs:143`），但子代理展示已完成（`docs/process/migration-plan.md:116`）。UI 若按能力位隐藏面板，功能就看不见了。

---

## 四、还需要接入的（含一处文档错误）

1. **R2 托管下载**：后端规则和测试已写好（`crates/runtime/src/download.rs` + `apps/desktop/src-tauri/src/commands/runtime_download.rs`，含手写 SHA-256、hash 不符即删、复用校验），Tauri 命令已注册（`apps/desktop/src-tauri/src/lib.rs:112-113`），但**前端零引用**，向导仍报"尚未实现"（`wizard-store.ts:148`）。这是当前最完整却没接上的一块。
2. **监督器文档过时**：`docs/architecture/runtime-adapter.md:200` 说"只有测试在调用"，但实际 `apps/desktop/src-tauri/src/session.rs:254,312-349` 已完整接入崩溃退避和重启。该改文档，不要重写代码。
3. **搜索索引缓存单例化**（见 §1.2）、**历史 O(n²)**（见 §1.2）。
4. **CI 盲区**：真实 OMP 测试是本地 `#[ignore]`，CI 只跑合成契约；`cargo test` 不含 app crate，每周三平台打包冒烟是唯一防线（`.github/workflows/ci.yml:68-96`、`docs/process/work-log.md:595-597`）。

---

## 五、中期建议

### P0 — 纯收益，无产品决策

- **接通 R2 前端**：向导 `obtaining` 步 → `download_runtime` → 进度事件；同步修 `wizard-store.ts:148` 和 `docs/architecture/implementation-notes.md:147` 的过时状态。这是公开发布闭环唯一的硬缺口。
- **修 `SessionIndex` 单例 + 历史 O(n²) + 能力位不一致**。

### P1 — 发布前后

- 接 `set_event_filter` delta 和 `get_session_lease`：一个防长会话变慢，一个防与终端冲突，都是 OMP 已提供但没用的现成能力。
- UI 按规范补齐：响应式断点、动效依赖、交互队列滑出、消息虚拟化。**不要引入强调色，守住 ADR-0007**。
- 登录流程与图片附件：决定公开版本要不要支持；不支持就在向导里明说，不要让用户填完 key 才发现走不通。

### P2 — 发布后

- MCP / Skills / Agent 管理放发布后，与 ADR-0007 的范围一致。
- 第二阶段适配器单独做，用来验证抽象层没泄漏 OMP 假设。
- 把"无 Provider 的启动失败分类"改造成 CI 可跑的冒烟，否则 CI 全绿只证明单元层没坏。

---

## 六、实施记录（审查后处理）

按本报告的 P0/P1 逐条处理的结果。**结论不是全部照做**：两条经核实后判定不可行或不划算。

### 已修

| 项                        | 处理                                                                                                                                          | 验证                                 |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| R2 前端零引用             | 向导 `obtaining` 步改为真实下载；版本从 `runtime.lock` 编译进二进制读取，渲染层不硬编码                                                       | 真实清单请求通过                     |
| `SessionIndex` 缓存永远冷 | 提为 Tauri 托管状态，四个命令共用                                                                                                             | 首次 3 ms、热调用 2–3 ms             |
| 历史回放 O(n²)            | 一次遍历建 `call id → result` 映射                                                                                                            | 14 个 history 测试通过               |
| 能力位不一致              | 三处 `subagents` 改为 `true`（渲染层确实处理该事件）                                                                                          | 门禁通过                             |
| 监督器文档过时            | 改写为现状，含预启动进程与为什么池子只一份                                                                                                    | —                                    |
| 消息列表无虚拟化          | **改做 memo**：`MessageItem` / `ToolCallItem` 原本每次流式 token 全量重渲染（含 Markdown 解析）。reducer 只替换目标条目，所以身份比较是精确的 | 新增测试锁定「未触及的消息保持引用」 |

### 判定不做（附理由）

**`set_event_filter {messageUpdates:"delta"}` 在当前 vendored 客户端下发不出去。**

- 服务端**确实接受**：手工发一条带 `messageUpdates: "delta"` 的帧，返回 `{"success": true, "data": {"messageUpdates": "delta"}}`。
- 但 vendored 的 `SetEventFilterCommand` 只有 `events` 字段，`MessageUpdates` 枚举存在于 `wire.rs` 却没有任何命令使用它（`SetEventFilterParams` 定义了但无人引用）。
- `RpcInbound` 只有四个变体（UI 响应、host tool 更新/结果、host URI 结果），没有通用命令帧，所以无法绕过命令结构体直接发。
- 规则禁止修改 vendored 代码。**要做这条，需要先升级 `omp-rpc` 的上游版本**，那是 ADR-0005 范围内的一次升级，不是本地补丁。

实测佐证这条值得在上游推动：让它数到 30 的一条回复，产生 21 个 `message_update` 帧，每帧的 message 长度是 0→2→8→14→…→80 字符的**累积全文**。也就是说 n 个 token 传了 O(n²) 字节。

**消息虚拟化暂不做。** 测了 DOM 构造：800 条消息 18 ms，而 memo 之后流式期间只重渲染正在变化的一条。在这个开销下引入虚拟化库，是给一个没测到的瓶颈买复杂度。触发点应该是「真实会话达到几百条且感受到卡顿」，届时再做，并有基准可依。

## 2026-12-09 全项目设计复审

基线为 `main@bd6b78d`，本机 Windows x64，OMP 19.4.6 与 `runtime.lock` 一致。审查覆盖 React 工作台、共享契约与设计系统、Tauri 命令、Rust 领域实现、Git、终端、配置持久化、诊断、构建和发布流程。判断依据包括当前源码、仓库内的真实 OMP 录帧、临时目录验证和浏览器操作。下文分别注明实测结果与从代码推出的影响。

**建议先修复授权和数据归属，再扩大试用。** 用户在界面里拒绝的操作、看见的提交文件、选中的历史版本，以及保存设置时明确修改的字段，都应与宿主最终执行的内容一致。下列几项已经涉及这些日常操作。

### 首先修复的授权与数据问题

1. **审批卡显示“批准选项已禁用”，实际仍有批准选项可用。** 真实写入录帧有“一次批准”“批准本会话内的写入”“拒绝”三个选项，适配器保留了三个选项，渲染层却只按第一个按钮的位置处理路径规则或钩子的拒绝。渲染测试只提供一个批准选项和一个拒绝选项。建议由适配器标注选项的授权语义，在宿主提交答复时核对请求、选项与用户规则。验收应让真实三选项通过完整应答链，覆盖两种批准、拒绝、顺序变化和无拒绝规则的正常审批。[真实录帧](../../crates/runtime-omp/tests/fixtures/real-turn-write-approval.jsonl#L26) · [适配器](../../crates/runtime-omp/src/approval.rs#L125) · [按钮判断](../../apps/desktop/src/features/conversation/ui/interaction-card.tsx#L286) · [现有测试](../../apps/desktop/src/features/conversation/ui/interaction-card.render.test.tsx#L21)

2. **文件历史混用了不同工作区的同名文件。** 保存前的快照写入同一应用目录，只记录工作区相对路径。列表也只按路径筛选，恢复命令按全局快照 ID 取内容，再写入调用时指定的工作区和路径。按这条代码路径，两个项目的 `README.md` 会共用历史和保留额度，用户可能把甲项目的内容恢复到乙项目。建议用跨重启稳定的工作区标识与规范化相对路径归档，恢复时比对快照所有者。旧记录无法确定归属时应保留内容，供用户辨认。验收应在两个工作区分别保存、重启、恢复同名文件，检查各自的历史和磁盘内容。[记录与查询](../../apps/desktop/src-tauri/src/commands/workspace.rs#L163) · [恢复命令](../../apps/desktop/src-tauri/src/commands/workspace.rs#L203) · [快照模型](../../crates/workspace/src/checkpoints.rs#L18)

3. **Git 面板显示的提交范围小于实际范围。** 在临时 Git 仓库只打开 `module`，面板数据里只有 `part.txt`，用产品的 Git 实现提交后，提交对象里同时出现了 `module/part.txt` 和此前已暂存的 `outside.txt`。原因是列表按工作区过滤，按钮用过滤后的数量，提交却使用整个仓库的暂存区。建议保留 Git 原生的仓库级提交语义，提交区呈现完整暂存清单并标出工作区外文件。验收比对面板路径、数量和实际提交对象，特别覆盖其他 Git 客户端已暂存的文件。[列表过滤](../../crates/git/src/lib.rs#L161) · [提交命令](../../crates/git/src/lib.rs#L533) · [按钮计数](../../apps/desktop/src/features/workspace/ui/git-panel.tsx#L248)

4. **编辑现有 MCP 服务会删除用户配置。** 表单只回填名称、传输方式和目标，把参数、环境留空，提交时还发送空 headers 和 timeout。宿主随后整体替换该服务。临时配置实测中，仅改服务目标就使原有参数、扩展字段及条目上的 `enabled: false` 消失，顶层无关字段仍在。未另列入禁用名单的服务还可能恢复启用。建议宿主按已修改字段合并，区分“保留”“修改”“主动清除”，已有凭据留在宿主。验收分别编辑一个 stdio 服务和一个 HTTP 服务，逐字段比较文件，覆盖未知字段、禁用状态和显式清空。[表单](../../apps/desktop/src/features/settings/ui/mcp-section.tsx#L190) · [启用状态读取](../../crates/runtime-omp/src/mcp.rs#L150) · [写入](../../crates/runtime-omp/src/mcp.rs#L241)

5. **切换一个 Skill 或 Agent 可能覆盖整份禁用名单。** 配置快读器遇到标准 YAML 块序列会放弃整个解析，并把失败当成空值。临时配置中分别放入一个已忽略 Skill 和一个已禁用 Agent，两种读取结果均为 `[]`。界面在这个结果上增删一项，随后通过 CLI 写回整张表。建议前端提交单项意图，宿主从官方结构化配置读取当前值，读取失败时保留原文件并提供重试。验收覆盖原有多项、来自终端的修改，以及连续切换两个开关。[解析与空值回退](../../crates/runtime-omp/src/config_file.rs#L158) · [读取入口](../../crates/runtime-omp/src/config_file.rs#L231) · [Skills 写回](../../apps/desktop/src/features/settings/ui/skills-section.tsx#L36) · [Agents 写回](../../apps/desktop/src/features/settings/ui/agents-section.tsx#L42)

### 会话、首次启动与工作区

- **同一项目的旧会话会从列表和搜索中消失。** 用同一个 cwd 目录内两个有效且 ID 不同的 JSONL 实测，索引只返回一条。扫描器每个目录只挑一个文件，存在旧版 `session.jsonl` 时还优先选它。依赖索引的历史定位和全文搜索也会漏项，原文件仍在磁盘。建议逐文件枚举并缓存，明确旧布局与重复 ID 的处理。用两个现代会话和一个旧布局会话验证列表、搜索、按 ID 打开和热刷新。[索引入口](../../crates/runtime-omp/src/session_index.rs#L145) · [文件选择](../../crates/runtime-omp/src/session_index.rs#L328) · [搜索](../../apps/desktop/src-tauri/src/commands/session.rs#L48)

- **切换会话时，旧请求可以回写新视图。** 宿主把不含会话 ID 的事件批次发往同一频道，每个前端句柄接收后以自己的 ID 确认。离线历史、异步 open 和事件消费也都能在切换后更新同一个 store。代码显示，两个打开操作重叠时可能出现错贴消息、错误状态或确认发给另一个会话。建议批次携带会话 ID 与运行代次，句柄先筛选再确认，历史和打开结果只有在目标仍为当前会话时才落入视图。验收应人为调换两个请求的完成顺序，并让旧会话在此时产生最后一批事件。[广播](../../apps/desktop/src-tauri/src/commands/session/open.rs#L116) · [监听与确认](../../apps/desktop/src/bridge/runtime-port.ts#L90) · [历史回写](../../apps/desktop/src/features/conversation/model/conversation-store.ts#L93) · [会话切换](../../apps/desktop/src/features/conversation/model/conversation-store.ts#L273)

- **预热进程没有可靠绑定本次会话参数。** 正常工厂接收会话 ID、cwd 和审批模式，预热工厂三项均为空。新 ID 尚未落盘时会跳过切换，已有 ID 的切换提交结果也被忽略。预热池耗尽时，池自己仍用无参数工厂新建进程。宿主登记的信息因此可能和真正执行命令的进程不同。建议仅在能确认目标与设置一致时复用，否则交给本次会话的工厂启动。对新旧会话、池有无进程两种状态，分别核对真实引擎的会话 ID、工作目录及审批模式。[工厂参数](../../apps/desktop/src-tauri/src/commands/session/open.rs#L29) · [绑定分支](../../apps/desktop/src-tauri/src/commands/session/open.rs#L186) · [池耗尽回退](../../apps/desktop/src-tauri/src/warm_runtime.rs#L88)

- **首次下载成功后，当前窗口仍可能认为引擎缺失。** 官方 Windows 构建清单可取得。代码中下载和复用成功都会返回路径，向导随后重新探测，但托管路径只在应用启动时登记，系统路径探测又会缓存首次未命中的结果。主界面的 Runtime 选择也只在挂载时执行一次。建议两个成功分支都立即登记已校验路径，重新探测并刷新主界面的 Runtime 选择。验收用没有系统 OMP 的环境，从下载或复用缓存一直走到同一窗口与真实 OMP 握手。本轮对首次安装的判断来自代码追踪。[向导](../../apps/desktop/src/features/setup/model/wizard-store.ts#L150) · [下载返回](../../apps/desktop/src-tauri/src/commands/runtime_download.rs#L49) · [启动登记](../../apps/desktop/src-tauri/src/lib.rs#L121) · [探测缓存](../../crates/runtime/src/discovery.rs#L115) · [界面选择](../../apps/desktop/src/app/App.tsx#L59)

- **Git 文件列表、暂存和 Diff 对路径的理解不一致。** 临时仓库实测，已跟踪的 `two words.txt` 被读成 `two`，重命名后的路径被读成相似度字段 `R100`。从子目录暂存会重复拼接目录名，干净的已跟踪文件查看 Diff 会整份显示为新增。建议按 porcelain v2 的记录类型分别解析固定字段并保留完整路径，统一 Git 命令的执行目录与 pathspec，确认未跟踪状态后再生成新增视图。用仓库根和子目录各测一遍普通、空格、重命名、已暂存、未跟踪、干净文件。[状态解析](../../crates/git/src/lib.rs#L271) · [Diff 回退](../../crates/git/src/lib.rs#L445) · [子目录暂存](../../crates/git/src/lib.rs#L503)

- **草稿、文件编辑和终端的寿命都比用户的任务短。** 浏览器实测，输入未发送的消息，进入设置再返回，草稿消失。编辑器代码在切文件时重置草稿，保存回调把旧草稿写回当前状态，空字符串也会回退为原文。终端还有独立的问题，从终端切到文件或 Diff 会卸载组件并关闭 PTY。建议消息草稿按会话保管，编辑缓冲按工作区和文件保管，保存结果只推进对应版本的基线，PTY 则由显式关闭操作结束。验收覆盖跨视图返回、保存期间继续输入、清空文件、切换标签后继续查看原终端任务。[消息草稿](../../apps/desktop/src/features/conversation/ui/composer.tsx#L54) · [保存回写](../../apps/desktop/src/features/workspace/ui/monaco-viewer.tsx#L72) · [空文本](../../apps/desktop/src/features/workspace/ui/monaco-viewer.tsx#L256) · [标签切换](../../apps/desktop/src/features/workspace/ui/artifact-pane.tsx#L60) · [PTY 关闭](../../apps/desktop/src/features/workspace/ui/terminal-pane.tsx#L140)

### UI、交互与可访问性

- **让选择工作区与开始工作连起来。** 首屏的侧栏和正文都在提示发送第一条消息。当前“打开文件夹”切换文件视图，新建对话命令另行创建 `cwd: null` 的会话。建议在工作区选择器和空态提供“在此工作区新建对话”，传工作区 ID 由宿主解析目录，顶栏在发送前显示本次会话的工作区。左栏留给最近会话和新建入口，正文保留输入框即可。验收从全新窗口选择文件夹，直到第一条消息对应的真实 cwd 与所选一致。[新建对话](../../apps/desktop/src/features/palette/model/default-commands.ts#L22) · [工作区选择器](../../apps/desktop/src/features/shell/ui/workspace-selector.tsx#L91) · [列表空态](../../apps/desktop/src/features/sessions/ui/session-list.tsx#L105)

- **在窄窗口保留停止操作和请求上下文。** 用合成 Runtime 在 960×600 和 1280×720 实测，待处理面板自动展开后盖住对话右侧和输入区的停止按钮，要先收起才能看到按钮。1440×900 时面板并排显示。建议宽度紧张时先在消息流靠近请求处显示摘要，或为面板预留空间，并在待处理状态保留可见的停止操作。验收要用鼠标和键盘分别完成“看见请求、定位相关消息、决定或停止”的全过程。[面板展开及宽度](../../apps/desktop/src/features/shell/ui/context-panel.tsx#L46) · [覆盖断点](../../apps/desktop/src/app/App.tsx#L260) · [停止操作](../../apps/desktop/src/features/conversation/ui/composer.tsx#L363)

- **审批标题先说明动作和目标，长内容单独展开。** 真实写入请求的标题带有工具名、路径和待写内容，展开的审批卡和收起的队列行都直接显示整段标题。在 336px 宽的面板里，长文件内容会把决定所需的按钮挤到后面。建议沿用工具调用行已使用的“动作、目标”结构，把工作区、文件和批准期限放在首屏，内容与差异可展开，保留原始请求供核对。用长路径和多行内容验收，确保仍能看到请求目标和拒绝操作。[录帧](../../crates/runtime-omp/tests/fixtures/real-turn-write-approval.jsonl#L26) · [审批标题](../../apps/desktop/src/features/conversation/ui/interaction-card.tsx#L70) · [队列行](../../apps/desktop/src/features/shell/ui/context-panel.tsx#L199) · [工具调用行](../../apps/desktop/src/features/conversation/ui/tool-call-row.tsx#L22)

- **用字号和点击面积区分可操作项。** 宽屏暗色设置页里，分组标题、设置名称、配置键、说明和部分控件共同使用 11px，小字有时还被截断。建议保留单色、现有焦点环与减少动态效果的支持，将设置名称和主要操作提高一个字号层级，扩大可点击行，把等宽小字留给路径和键名。用长中文标签、键盘焦点和系统缩放检验可读性。现有 60 对 token 对比度通过，只覆盖颜色配对。[字号 token](../../packages/ui/src/styles/theme.css#L246) · [设置行](../../apps/desktop/src/features/settings/ui/setting-row.tsx#L63) · [材质降级](../../packages/ui/src/styles/glass.css#L103)

- **设置页部分失败时应保留可用功能。** 读取引擎设置和模型共用一个 `Promise.all`，任一失败就整页返回错误，外观、诊断和导航也一起消失，错误页没有就地重试。建议先展示本地导航，远端或引擎数据按分组显示加载、空、错误、有数据和边界状态。验收让模型读取失败，同时从同一页调整主题、打开诊断并单独重试模型。[加载](../../apps/desktop/src/features/settings/ui/settings-view.tsx#L55) · [错误整页返回](../../apps/desktop/src/features/settings/ui/settings-view.tsx#L129)

- **中文输入法确认候选词时应保留草稿。** 输入框在处理回车和斜杠菜单前没有检查输入法组合态，存在确认候选词时选中命令或误发消息的风险。建议把组合态判断放在快捷键处理之前，用 Windows 中文输入法分别验收普通消息和斜杠查询，完成选词后再次回车才提交。[输入事件](../../apps/desktop/src/features/conversation/ui/composer.tsx#L271)

- **钩子设置应反映已接通的事件。** 表单提供七种事件，本轮追踪到实际从产品界面触发的只有审批请求。建议让选项显示事件可用性，保留已有配置，并提供最近执行结果或失败原因。每个标为可用的事件都应能在对应的真实操作中触发一次。[钩子选项](../../apps/desktop/src/features/settings/ui/hooks-section.tsx#L92) · [调用点](../../apps/desktop/src/features/conversation/ui/interaction-card.tsx#L200) · [错误回退](../../apps/desktop/src/bridge/hooks.ts#L112)

### 架构、性能、隐私与交付

- **保留 Runtime 适配器和共享契约，让新增能力经过同一条链。** 官方客户端、领域事件、真实录帧与合成 Runtime 让同一套 UI 可以离线验证。当前桌面打开逻辑只将 `omp` 分发给真实引擎，其余 ID 统一走合成实现。建议产品说明区分当前可用与规划中的 Harness，适配第二个真实引擎时直接用现有契约检验发现、打开、审批和能力声明。向导直接引入 Tauri API，探测接口也只用 TypeScript 泛型声明返回类型，建议移入 bridge，并沿用现有事件批次的边界校验做法检查 DTO。[分发](../../apps/desktop/src/bridge/runtime-port.ts#L160) · [批次校验](../../apps/desktop/src/bridge/runtime-port.ts#L55) · [向导导入](../../apps/desktop/src/features/setup/model/wizard-store.ts#L10) · [探测 DTO](../../apps/desktop/src/bridge/runtime.ts#L14)

- **让工程门禁覆盖仓库写下的边界。** 架构脚本只扫描渲染端和 packages 的 TS/TSX，当前通过时仍存在上述越层导入。自有 Rust 文件含测试在内，OMP 适配入口 1,509 行，Git 入口 667 行，会话命令 608 行，均超过项目约定的 400 行。设计扫描使用指定 CSS/HTML，终端主题在 TSX 内的裸色回退未被检查。建议给 import 限制与裸色扫描加入能触发失败的样例。维护 Rust 入口时可按启动、事件、命令及测试职责拆分。CI 的 Rust 单测排除桌面宿主，桌面三平台任务执行编译检查。建议至少一条 CI 作业实际运行宿主测试。[架构脚本](../../scripts/check-architecture.mjs#L27) · [设计扫描](../../scripts/design-lint-app.mjs#L39) · [终端颜色](../../apps/desktop/src/features/workspace/ui/terminal-pane.tsx#L28) · [CI](../../.github/workflows/ci.yml#L58)

- **分别衡量首屏和首次打开工作区的成本。** 生产构建的主入口 JS 为 522,340 字节，按需加载的工作区 JS 为 3,222,223 字节，TypeScript worker 为 6,963,120 字节，均为未压缩文件大小。建议保留按需加载和对话列表窗口，分别测量安装版冷启动到可输入、首次打开文件到可编辑、长会话流式输入时的响应，再决定是否拆分 Monaco 语言或终端资源。[工作区懒加载](../../apps/desktop/src/app/App.tsx#L38) · [消息窗口](../../apps/desktop/src/features/conversation/model/message-window.ts#L17)

- **诊断导出应按字段处理凭据并允许预览。** 代码中日志脱敏按空白切词，授权头后只额外消费一个词。如果这个词是认证方案，后面的凭据可能仍会出现在日志里。诊断导出会带入原日志和本机路径，复制按钮直接写入剪贴板。建议在写日志时遮蔽完整授权字段，在导出界面提供可读预览，用虚构凭据验证日志与报告。实际外发依赖用户自行分享，本轮结论来自源码。[脱敏](../../apps/desktop/src-tauri/src/logging.rs#L147) · [报告拼接](../../apps/desktop/src-tauri/src/logging.rs#L276) · [复制入口](../../apps/desktop/src/features/settings/ui/diagnostics-section.tsx#L54)

- **使手工发布的标签、构建和说明能互相核对。** 工作流声明了必填的 `inputs.tag`，但两个 checkout 和草稿 Release 都没有使用这个值。建议手工运行时解析一次目标标签，构建与发布使用相同的提交和标签。README 还将托管下载列为待做，数据边界漏了 MCP 配置直接写入、文件快照和下载流量，许可证写着“待定”，根目录已有 MIT 许可。发布前应依据本次构建的真实功能更新说明，包括下载可用的条件。[发布工作流](../../.github/workflows/release.yml#L12) · [产品说明](../../README.md#L18) · [数据边界](../../README.md#L32) · [许可证](../../LICENSE)

### 本轮验证记录

- `bun run check:all` 在 Biome 检查已有的迁移计划 Markdown 表格格式时退出。分开运行的 typecheck、前端 44 个测试文件共 357 例、设计检查（81/81 个 token、60 对对比度）、架构检查、Runtime 版本锁检查、项目 Rust 格式与 Clippy 检查，以及 `cargo test --workspace` 均通过。全量命令的状态仍应记为失败。[格式位置](../process/migration-plan.md#L145) · [门禁定义](../../package.json#L24)
- `bun run build` 和 `bun run tauri build --debug` 成功，本机生成了 Windows x64 的 MSI 和 NSIS 安装包。浏览器用合成 Runtime 走过向导、发送消息、待处理请求、模态框、工作区空态、设置和主题，并在三种窗口尺寸检查布局。Git、MCP、禁用名单解析和会话索引均使用隔离数据验证。
- 本轮未执行安装包全新安装、真实 Provider 对话、macOS/Linux 真机、中文输入法候选确认、读屏或高 DPI 多屏验收。优先补一条安装版路径，在无预装引擎的机器上下载、绑定工作区、发送消息、处理审批，然后切换会话并恢复同一文件。

## 2026-12-09 安装版与发布路径复审

### 装包之后在哪一步卡住

| 实测场景                                                     | 观察                                                                                                                                                                                                                                             |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 双击现有的散装 `target/debug/minds-desktop.exe`，Vite 未运行 | Windows 正文直接显示 Microsoft Edge 的 `localhost 拒绝连接`。这个文件和 MSI 内的可执行文件哈希不同。                                                                                                                                             |
| 运行从 MSI 解出的 x64 调试构建                               | 无需 Vite，能显示原生窗口、向导和对话。默认右键仍有刷新、打印、另存为和检查，窗口是系统标题栏叠加应用工具栏。                                                                                                                                    |
| 本机已配置的 OMP 19.4.6 直接走官方 `rpc-ui`                  | 单次到 `ready` 约 951 ms，`get_state` 成功且有当前模型。没有向现有 Provider 发送消息。                                                                                                                                                           |
| 隔离 OMP 配置，未提供模型或凭据                              | 未收到 `ready`。同一引擎改用仅绑定本机回环地址的测试模型后，约 1,020 ms 收到 `ready`，固定消息收到 5 个结构化更新并完成，第一段预设内容在发送后约 93 ms 到达。                                                                                   |
| 新 WebView 配置 + 上述本地测试模型 + MSI 提取程序            | 完成向导后，顶栏读作「AI 引擎就绪」，正文持续「正在连接 AI 引擎」，发送不可用。用 `Ctrl+N` 新建会话后，界面显示本地测试模型，发送通过真实 OMP 到达回环服务，界面显示完整回复 `MINDS_LOCAL_OK`。回环服务共收到两次请求，分别来自直连 RPC 和桌面。 |

这组测试把最长的故障缩小到了 Minds 首会话的生命周期。产物字样和引擎状态同时需要改。散装开发二进制应明确依赖 Vite，桌面用户入口只提供带资源的 MSI/NSIS 或明确可脱离 Vite 的构建。MSI 本身这次只做了解包和执行，还需要安装、卸载、升级真验收。远端模型凭据、代理和模型可用性依然需单独验证。[构建特性说明](../../apps/desktop/src-tauri/Cargo.toml#L16) · [Windows UI 复审](../design/interface-redesign-proposal.md#24-2026-12-09-windows-安装包界面复审)

### 最关键的生命周期问题

1. **高度吻合的首批事件竞态。** Rust 的 `open_session` 会先启动泵并广播。渲染层等调用返回，创建句柄后才通过 `events()` 注册监听。预热很早完成时，`bound` 可能先于监听发出，前端唯一将其推进到 ready 的事件就会丢。实测的首会话挂起、新建恢复与该顺序一致，仍需加时序记录确认每次的送达情况。当前广播也缺会话 ID 和运行代次，快速切换能发生同类竞态。先用冷启动保证会话正确绑定，并让会话快照（ID、cwd、模型、权限、状态、事件 cursor）具备可查询和重放的交接，再恢复预热。验收故意让引擎先于 WebView 就绪，测试首开、重连、快速切换和任意批次乱序。[泵启动](../../apps/desktop/src-tauri/src/session.rs#L201) · [广播](../../apps/desktop/src-tauri/src/commands/session/open.rs#L116) · [前端监听](../../apps/desktop/src/bridge/runtime-port.ts#L115) · [ready 转换](../../apps/desktop/src/features/conversation/model/conversation-state.ts#L241)
2. **顶栏、向导与会话使用了不同的“就绪”含义。** 顶栏白点来自二进制探测，向导的“已经配置好了”只是手动继续。建议在同一处逐步显示引擎发现、版本检查、RPC 握手、会话绑定、模型可用性和第一次请求的结果。有错误时显示实际失败阶段和针对性的操作，例如重新连接模型、复制脱敏诊断、重新检测安装路径。对话断线时允许保留草稿和打开既有历史。合成演示应由用户显式进入，安装版的失败保留可见原因。[状态点](../../apps/desktop/src/components/runtime-status-dot.tsx#L26) · [模型连接步骤](../../apps/desktop/src/features/setup/ui/setup-wizard.tsx#L137) · [Runtime 选择](../../apps/desktop/src/app/App.tsx#L59)
3. **第一次安装和权限配置要跟随真正启动的进程。** 下载后立即登记校验路径并让发现缓存重算，支持不重启复检。新任务使用用户选中的项目、模型及本次权限，不依赖旧端口构造时捕获的权限。当前“只读”文字承诺写入会被拒绝，但 OMP 实际收到 `always-ask`，路径裁决也只处理识别出的目标。先以宿主能核验的能力描述档位，并用文件、命令和写前审批的真实记录验收拒绝策略。[托管安装](../../apps/desktop/src-tauri/src/commands/runtime_download.rs#L38) · [下载路径登记](../../apps/desktop/src-tauri/src/lib.rs#L121) · [权限映射与缓存](../../apps/desktop/src/features/conversation/model/runtime-port.ts#L37) · [路径判定](../../apps/desktop/src/features/conversation/ui/interaction-card.tsx#L227)

### 最快出现一个值得使用的版本

| 顺序                      | 交付给试用者的能力                                                                      | 完成条件                                                                                                                                          |
| ------------------------- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1. 先让首轮稳定           | Windows 安装包、一个真实 OMP 版本、明确的模型连接入口、新建项目会话                     | 已配置、未配置、引擎缺失或版本不匹配都各有可恢复路径。使用本地测试模型从干净 WebView 界面发出首轮，不借助刷新或额外新建。                         |
| 2. 再让真实项目任务可控   | 打开仓库、请求与停止、审批、看 Diff、恢复。选中项、cwd、工具权限和 Git 提交清单都能看见 | 写前确认覆盖所有允许选项。两个工作区同名文件互不混用，切到设置或工作台时，草稿、终端和进行中任务保留。MCP 与启停操作保留未编辑的数据。            |
| 3. 集中打磨桌面交互       | 项目首页、一个常驻任务面板、语义右键、整合标题栏、缩放和键盘                            | 新用户不用问开发者便能完成一个任务。测试真正装出来的 Windows 构建，核对系统窗口操作、100–200% 缩放、最小窗口、读屏与中文 IME。                    |
| 4. 加一项可感知的自研机制 | 在同一任务看见修改、检查结果与可恢复基线                                                | 先接自研的 `goalGate` + `editCheck` + `reviewGate`。只有实际执行验证成功才显示「已验证」。Repo Map 随后用任务到完成的时间和少读多少文件证明收益。 |

第 1–2 步是发布阻断点。最难的是跨进程维护「同一会话、同一 cwd、同一权限、同一批结果」，以及允许重试时确保写操作和审批不重复。窗口整合的难点是保留各平台非客户区行为。研究机制最大的难点是用同一份项目任务证明效果与安全性。旧审查里写的“delta 尚不可发”已经过时，当前 OMP 适配器已通过官方客户端请求 delta。这项工作保留即可。[增量](../../crates/runtime-omp/src/lib.rs#L520) · [103 项机制及自研模块](07-mechanisms-to-adopt.md#6-2026-12-09-落地核查) · [界面改造](../design/interface-redesign-proposal.md#24-2026-12-09-windows-安装包界面复审)

### 怎样感觉快，以及怎样验收

- **把四段时间分开测。** 从进程启动到窗口可点击、从新建任务到 OMP 绑定、从发送到首个模型片段、从片段到 UI 绘制。前两段属于桌面端，第三段受 Provider 影响，第四段受 IPC 和渲染影响。此次直接 RPC 的约 1 秒/93 ms 是回环单次观察，早期“9 ms 切会话”是文件历史先出屏的口径，二者都不能代表公网实际首字或可发状态。用不传真实代码的回环固定服务建立基线，再用已配置的测试 Provider 单独测网络与鉴权。
- **先快出可操作的壳，再让工作区服务按需起来。** 让用户能浏览项目、历史和写草稿，实际发送等绑定后执行。模型与权限状态只查需要的那次，Monaco、xterm、模型目录、Git 扫描和原生玻璃保持按需。后台预热只有在能证明绑定和首批事件可靠后才用于提速。
- **沿用已有增量与批处理，测出具体卡顿再改。** 会话与事件带 ID、代次和游标，窗口内只重算变化的行，滚动跟随以用户位置为准。用 500 和 2,000 条历史、长代码块、并行工具输出和窄窗口记录 p50/p95、每帧合批量、主线程长任务与滚动锚点。初期建议把 UI 操作反馈目标定为 100 ms 内，流帧到绘制的 p95 目标 32 ms 内，实际表现再定预算。冷启动和拖动时让背景材质降级，保住输入响应优先级。[事件泵](../../crates/runtime/src/pump.rs) · [消息窗口](../../apps/desktop/src/features/conversation/model/message-window.ts)

### 发布与 GitHub Issues

本次查询时 `SlumberMin/Minds` 是公开仓库，已启用 Issues，开放工单及已发布 Release 列表均为空。Issue 适合记录单一问题、环境、实际和期望结果及验收条件。修复后的 PR 用 `Fixes #编号` 关联。复制诊断前应去掉本机绝对路径、密钥、模型授权信息和用户对话。首个 Windows 试用包要从 tag 构建，附件带版本与架构，说明兼容的 OMP 版本和配置入口。公开发行前验证签名、干净环境安装与卸载、升级时保留历史和配置、启动无需 Vite。当前草稿工作流可以复用，先补手工 tag 的贯通与安装应用的首轮冒烟。[GitHub Issues](https://github.com/SlumberMin/Minds/issues) · [发布工作流](../../.github/workflows/release.yml)

| 顺序 | 可直接用的 Issue 标题                            | 关闭条件                                                                         |
| ---- | ------------------------------------------------ | -------------------------------------------------------------------------------- |
| 1    | 首次设置完成后停在“正在连接”，手动新建会话才恢复 | MSI 解包与干净安装均可在本地模型下完成第一轮。覆盖启动事件早于监听。             |
| 2    | 引擎探测、下载和模型连接缺少同一个可恢复状态     | 无引擎、下载成功、版本冲突和鉴权失败都有对应操作，下载后同一窗口能重检。         |
| 3    | 打开工作区后，新建任务没有在该目录运行           | 顶栏、宿主绑定和工具执行的 cwd 一致，填写草稿可跨视图返回。                      |
| 4    | 路径规则或钩子拒绝时，宿主仍应核对每一种批准     | 真实三选项录帧通过。拒绝时每个批准语义都由宿主阻止，拒绝按钮可用。               |
| 5    | 文件历史需要按工作区和相对路径归档               | 两个项目的同名文件分别保存、重启、恢复，结果和快照归属一致。                     |
| 6    | Git 面板展示完整提交范围                         | 子目录和仓库根的暂存清单与提交结果一致。                                         |
| 7    | 编辑已有设置时保留用户未修改的字段               | MCP 只改目标时，保留认证状态、参数和未知字段。Skill/Agent 单项开关另取工单验证。 |
| 8    | 正式构建用项目与会话菜单替换 WebView 默认右键    | 空白正文无网页菜单，项目对象菜单支持右键、键盘和焦点恢复。                       |
| 9    | 把重叠的窗口标题栏和应用工具栏合为一条           | Windows 保留拖拽、吸附、最小化、关闭与系统菜单，缩放后操作区无覆盖。             |
| 10   | 项目任务可查看 Diff 并以本地检查结果完成验证     | 用小仓库跑通修改、Diff、验证失败重试、验证成功和恢复。                           |

以上工单已发布为 GitHub #1–#10。工作台与模型设置的实装位置和交接规格见设计文档。[工单列表](https://github.com/SlumberMin/Minds/issues) · [桌面界面重设计交接](../design/interface-redesign-proposal.md#25-2026-12-09--桌面界面重设计交接)

后续实现将订阅移到打开会话之前，并按会话 ID 接收首批事件。Windows 调试版完成向导后，首个会话已通过 OMP 和回环模型完成一轮请求。工单 #1 的正式安装包验收仍待完成。[验证记录](../design/interface-redesign-proposal.md#256-本轮验证) · [首会话工单](https://github.com/SlumberMin/Minds/issues/1)

## 2026-12-09 提交增量与发布复审

基线为 `main@44a1f6a`，本地与 GitHub 当时一致。主分支共有 168 笔提交，本轮对照上一份界面交接 `34a8ea0` 之后的 25 笔提交，核对了 120 个变更文件涉及的发布、会话、工作区、配置和界面入口。[完整提交差异](https://github.com/SlumberMin/Minds/compare/34a8ea0...44a1f6a)

本机 `bun run check:all` 通过，前端 379 项测试通过，Biome 报告 7 条 CSS 选择器优先级警告。Windows 调试构建通过。用独立配置运行 OMP 官方 `models ls --json`，确认它能识别普通 YAML 里的回环测试模型。浏览器预览实测与桌面 UI 的后续验收在设计交接中记录。当前基线的正式安装、桌面首条回复、远端服务商和平台窗口行为仍待实机验收。[界面复审](../design/interface-redesign-proposal.md#258-当前界面复审)

### 发布阻断项

1. **macOS 与 Linux 构建失败。** `ed82aa5` 把 `snap-layout:default` 放在公共 Tauri 权限里，Snap 插件却只在 Windows 编译。该基线的 GitHub CI 在 macOS、Linux 的应用检查报 `Permission snap-layout:default not found`，Windows 应用检查通过。把 Snap 权限放进 Windows 专属 capability，三平台实际通过 `custom-protocol` 应用构建后再生成产物。[失败的 CI](https://github.com/SlumberMin/Minds/actions/runs/48289312438) · [公共权限](../../apps/desktop/src-tauri/capabilities/default.json#L14) · [Windows 依赖](../../apps/desktop/src-tauri/Cargo.toml#L52)
2. **引导会将合法模型配置显示为零。** 引擎状态和设置目录都将 `models.yml` 交给 JSON 解析器。引擎解析失败后返回零，向导据此提示对话会失败。设置中的网页登录又要求当前会话可用，形成恢复入口和会话连接的依赖。复用已接入的 OMP 官方模型查询，依次展示引擎兼容性、模型发现与认证、会话绑定和请求结果。连接失败时保留草稿，并提供能离开失败会话使用的配置或认证路径。[引擎模型计数](../../apps/desktop/src-tauri/src/commands/engine.rs#L122) · [官方模型查询](../../apps/desktop/src-tauri/src/commands/settings.rs#L291) · [登录入口](../../apps/desktop/src/features/settings/ui/login-section.tsx#L14)
3. **放弃改动时，恢复快照可能没有保存。** 读取文件失败或 `store.record` 失败后，宿主仍调用 Git 放弃改动。先确认请求范围内的恢复材料均已可靠保存并可读取，再放弃。用临时仓库覆盖快照写入失败及两个工作区同名文件，确认失败时文件原内容仍在。[放弃改动命令](../../apps/desktop/src-tauri/src/commands/git.rs#L59)

### 25 笔提交复核

| 范围             | 已核对的提交                                                                                      | 接下来还需覆盖                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------- | ------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 配置保留与审批   | `7164349`、`bc1cf75`、`d569b09`、`d67d587`、`6b5216c`                                             | MCP 字段保留、禁用名单读取、审批选项语义和宿主复核已落地。用真实 OMP 核对拒绝、钩子失败反馈、旧配置升级及未知字段保留。[审批验收记录](../process/work-log.md)                                                                                                                                                                                                                      |
| Git 与快照       | `4772b27`、`e7989fd`、`b6a2a93`、`95b24e9`                                                        | 暂存范围、恢复归属和分支切换已接。先处理快照写失败，再验子目录暂存、分支切换、重启后恢复，以及目录归属。                                                                                                                                                                                                                                                                           |
| 引擎与模型       | `8d43ea9`                                                                                         | 覆盖仅通过 OAuth 配置的模型、标准 YAML、自定义配置目录、版本不匹配、鉴权失败及重试成功。                                                                                                                                                                                                                                                                                           |
| 会话和工作区     | `de7b59c`、`825f26f`、`bbe6ff2`                                                                   | 同目录的会话索引只选一份文件，旧会话和搜索结果会漏列。前端重放读取了 `complete`，仍按相同路径消费不完整批次。枚举目录内所有有效会话，并为超出重放窗口的情况从权威快照或历史重建。实机验工作区 cwd、WebView 重载、项目间切换和隐藏后重新显示的终端。[会话索引](../../crates/runtime-omp/src/session_index.rs#L328) · [重放逻辑](../../apps/desktop/src/bridge/runtime-port.ts#L217) |
| 项目检查         | `acb2526`                                                                                         | 已显示真实退出码。结果按预设 ID 写入，切工作区后旧请求可能回填，修改文件后旧结果仍显示通过。使用工作区、任务、运行 ID 和受检版本记录结果，文件改动后将结果标为过期。补取消和失败重试验收。[检查面板](../../apps/desktop/src/features/workspace/ui/checks-panel.tsx#L22)                                                                                                            |
| 原生窗口与右键   | `a4d8b29`、`ed82aa5`                                                                              | 已接会话和文件树对象菜单及单层标题栏。补消息、工具输出和 Diff 的对象操作，验键盘菜单、焦点恢复、系统菜单、吸附与边缘缩放。                                                                                                                                                                                                                                                         |
| 材质、控件与动效 | `a7a7632`、`bc2c63a`、`a8da5d2`、`9c57168`、`273b5e6`、`8df6e65`、`f13b751`、`16bce87`、`44a1f6a` | 已接强调色、浮层、反馈和分段控件。按页面层级收敛胶囊样式，补浅深色、高 DPI、键盘和减少动态效果的实机矩阵。[页面改动和验收规格](../design/interface-redesign-proposal.md#258-当前界面复审)                                                                                                                                                                                          |

### 从候选包到试用

复审时 GitHub #1–#10 已关闭，发布页尚无安装资产。手动发布接收 `tag` 输入，构建 checkout 和生成发布草稿时均未使用该输入。先使构建、草稿标签和产物对应同一个 ref，记录 SHA、版本、架构和安装包校验值。公开发布前补签名、安装、卸载和升级保留检查。[发布工作流](../../.github/workflows/release.yml#L8) · [工单列表](https://github.com/SlumberMin/Minds/issues?q=is%3Aissue+is%3Aclosed) · [发布页](https://github.com/SlumberMin/Minds/releases)

先处理三个发布阻断项，再拿同一份候选 Windows 安装包在干净环境走通「安装 → 配模型 → 打开小项目 → 发首条消息 → 审批一次写入 → 查看实际 Diff → 运行检查 → 恢复或保留」。分别记录会话 cwd、实际写入位置、拒绝后的目录状态、退出码和恢复后的文件内容。模型先用回环固定响应，再用授权的测试服务商覆盖认证、超时和重试。工作区、任务、Diff、检查与恢复都能从同一项任务找到后，才适合邀请未参与开发的用户试用。[任务机制落地状态](07-mechanisms-to-adopt.md#后续提交中的机制增量)
