# Minds 中期审查报告

> 日期：2026-12-07
> 范围：性能、UI、OMP 功能对齐、待接入项
> 方法：读取进度文档与架构/设计 ADR，逐项对照实际代码与前端接线；只列有代码或文档行号支撑的结论。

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
