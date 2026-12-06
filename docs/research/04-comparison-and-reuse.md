# 三项目对照：功能、复用与迁移成本

> 基线：OMP `ade4d525` (19.4.6) · OMP Studio `1198e2d` (0.2.14) · omp GUI `3775e09` (1.4.0)。三者均为 MIT。
>
> 单项目细节见 [01](01-oh-my-pi-runtime.md) · [02](02-omp-gui.md) · [03](03-omp-studio.md)。标注"扫描"的条目来自自动化扫描。

## 1. 技术栈对照

| 维度          | OMP Studio                 | omp GUI                       | **Minds 目标**                 | 迁移动作               |
| ------------- | -------------------------- | ----------------------------- | ------------------------------ | ---------------------- |
| 桌面外壳      | Electron 43                | Electron 36                   | **Tauri 2**                    | Host 层重写            |
| 后端语言      | TypeScript（Node 主进程）  | TypeScript（Node 主进程）     | **Rust**                       | 行为移植，非代码移植   |
| 前端          | React 19                   | React 19                      | **React 19**                   | 保留                   |
| 语言          | TS 严格档                  | TS strict                     | **TS 严格档**                  | 保留并加强             |
| 构建          | Vite 6                     | Vite 6 / electron-vite        | **Vite 8**                     | 小改                   |
| 包管理        | npm                        | Bun                           | **Bun**                        | 一致                   |
| 样式          | 手写 CSS                   | Tailwind v4 + 自研 token      | **Tailwind v4 + shadcn/ui**    | token 重定义，组件重建 |
| 状态          | 自研 reducer               | Zustand 5                     | **Zustand 5**                  | 一致                   |
| 编辑器        | CodeMirror 6               | CodeMirror 6                  | **Monaco Editor**              | 替换                   |
| 终端          | xterm 6 + node-pty         | xterm 5                       | **xterm.js + Rust PTY**        | 前端保留，后端重写     |
| Markdown      | react-markdown             | react-markdown + 自研流式分块 | **Streamdown**                 | 评估后取舍（见 §5）    |
| 图表          | —                          | chart.js                      | **ECharts**                    | 新引入                 |
| 动画          | 自研 motion 层             | CSS                           | **Motion**                     | 新引入                 |
| Lint / Format | 无（自研脚本）             | Biome 2                       | **Biome 2 + rustfmt + clippy** | 一致并扩展到 Rust      |
| 测试          | node --test + vitest       | vitest + playwright           | **vitest + cargo test**        | 统一为单一框架         |
| Runtime 来源  | 自编译的**打补丁** Runtime | 自编译的 fork Runtime         | **官方二进制**                 | 不沿用任何一方的做法   |

**结论**：两个参考项目的前端都与目标栈相近，omp GUI 重合度最高；真正的断层在 **Electron 主进程 → Rust**。迁移成本几乎全部集中在 Host 层，前端是低成本搬运。

## 2. 架构对照

| 关注点        | OMP Studio                                                        | omp GUI                         | Minds                                           |
| ------------- | ----------------------------------------------------------------- | ------------------------------- | ----------------------------------------------- |
| 与 OMP 通信   | 打补丁的 `--mode studio-host` + Bridge RPC；辅以 `omp --mode rpc` | `omp --mode rpc-ui` NDJSON      | **`omp --mode rpc-ui` + 官方 Rust 客户端**      |
| 协议类型      | 自有类型化协议 + 逐字段校验                                       | 3017 行手工镜像 OMP 类型        | 前端只认自有领域类型；OMP wire 类型封在适配器内 |
| 帧解析 / 分片 | 自研                                                              | 自研 `rpc-bridge.ts`            | 由官方客户端承担                                |
| 进程模型      | Host 托管的多会话 + lease                                         | 每标签页一个 sidecar            | 每个活动会话一个 Runtime 进程，Rust 监督        |
| Runtime 获取  | 签名托管控件 + fail-closed 分类                                   | 内嵌自编译、闭环                | 系统检测 + 校验清单的托管下载                   |
| 工作区        | Host 独占注册表，路径不出边界                                     | 标签页 + 工作区目录             | 借鉴 Studio 的无路径 read model                 |
| 审批          | 专用 ApprovalCard + 回执防重                                      | 文本契约识别 + 审批对话框       | 适配器单点分类 + 契约测试                       |
| IPC           | 固定命名通道，无逃生舱                                            | `window.omp` 单面 API（584 行） | Tauri 类型化命令 + 最小 capability              |
| 主题          | 自研 token + 手写 CSS                                             | 119 个 `--omp-*` token          | 自有语义 token，Light / Dark / System           |

## 3. 功能对照表

"OMP 原生"一列给出的是 Runtime 自身已提供的能力，即 Minds **不应重造**的部分。

| 功能                 | OMP 原生能力                                                                                                           | OMP Studio                      | omp GUI                                  | Minds 规划                                            |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------- | ---------------------------------------- | ----------------------------------------------------- |
| 多模型 / 多 Provider | 60+ Provider；`get_available_models` / `get_model_picker` / `set_model` / thinking level；`models.yml`；login / logout | 模型配置页（2665 行）           | Provider 窗口，OAuth、密钥掩码、模型发现 | Phase 4：走 RPC + `omp config`，合并式写 `models.yml` |
| 多 Agent 并行        | `task` 工具 + worktree 隔离；`set_subagent_subscription` / `get_subagents` / `cancel_subagent` / `steer_subagent`      | AgentHub、SubagentsPanel        | agents / tasks 面板                      | Phase 2 订阅；Phase 3 Agent 管理 UI                   |
| 多 Harness           | Agent 定义 = Markdown + frontmatter；自定义工具；extensions；`omp agents`                                              | AgentSwitcher、Agent 定义 CRUD  | 有限                                     | Phase 3：Agent / Harness 管理（文件即定义）           |
| MCP 管理             | `mcp.json`（项目 / 用户）；MCP 工具自动进入工具面                                                                      | CapabilitiesPage                | 设置中支持                               | Phase 4：合并式写入 + 状态展示                        |
| Skills 管理          | 多 provider 发现；`omp skills`；Skillshare                                                                             | skillshare 集成                 | 插件市场（计划完成）                     | Phase 4                                               |
| 工具权限             | tier × policy × `approvalMode`；审批走 `extension_ui_request`                                                          | ApprovalCard + 回执防重         | 审批对话框、`approval-prompt.ts`         | Phase 2：审批交互；Phase 4：权限策略 UI               |
| 终端与代码编辑       | `bash` 工具（非交互式）                                                                                                | xterm + node-pty、CodeMirror    | xterm 终端面板、CodeMirror               | Phase 3：xterm + Rust PTY、Monaco                     |
| 文件管理与工作区     | 无（Runtime 以 cwd 为界）                                                                                              | **Workspace 注册表 + 无限画布** | 工作区浏览器                             | Phase 3：Workspace 注册表（借鉴 Studio）              |
| 浏览器操作           | `browser` 工具（Puppeteer）、browser-relay                                                                             | 托管浏览器（chrome-*）          | browser-host                             | Phase 5 评估；能力已在 Runtime                        |
| Git 与 Worktree      | `omp worktree`、`git` 子命令、task 隔离                                                                                | git-service、git-log            | —                                        | Phase 3                                               |
| 会话历史与上下文     | `get_messages_page`、`switch_session`、`fork`、`branch`、`navigate_tree`、`compact`、`export_html`                     | 归档直读分页                    | 会话索引 + 会话树                        | Phase 2（列表需自行索引，见风险 R1）                  |
| 自动化工作流         | slash 命令、TTSR、`goal`、cron 类能力有限                                                                              | 编排画布                        | scheduler 定时任务、Bots                 | Phase 5                                               |
| 多 Runtime 接入      | —                                                                                                                      | —                               | —                                        | Runtime Adapter 抽象，Phase 1 起即按此分层            |

## 4. 各自最优秀的实现

**omp GUI**

1. `renderer/lib/streaming-markdown.ts` —— 稳定块 / 尾块切分，流式 Markdown 不重复解析；
2. `main/sidecar.ts` + `sidecar-pool.ts` —— sidecar 生命周期工程（崩溃退避、generation 防僵尸、预热接管、会话归属、审批路由）；
3. `e2e/sidecar-fixture.ts` —— 无凭证合成 sidecar 的 e2e 模式；
4. `scripts/check-protocol.ts` —— 对上游协议的编译期契约校验；
5. `main/models-config.ts` —— 保留未知字段的合并式 YAML 写入。

**OMP Studio**

1. `studio-host/src/workspace-registry.ts` —— 路径不出边界的无路径工作区 read model；
2. `studio-host/src/runtime-resolver.ts` —— fail-closed 的 Runtime 分类与探针；
3. `studio-protocol` —— 逐字段校验的协议层（"parse, don't trust"）；
4. `transport-desktop/src/channels.ts` + `command-arbiter` / `receipt-registry` —— 固定通道与审批回执防重；
5. `apps/renderer/src/InteractionDeck.tsx` —— 审批 / 提问 / 表单卡片队列；
6. 本地 IPC 安全：`bridge-auth.ts`、`socket-paths.ts`、`pty-ticket.ts`、`windows-job-object.ts`。

## 5. 复用决策清单

处置分为四类：**直接复用**（搬运代码）、**移植**（保留行为与测试、换语言）、**借鉴**（重写设计）、**放弃**。

### 5.1 直接复用 —— omp GUI 渲染层纯逻辑 ✔

均为 MIT、纯 TS、不依赖 Electron，按需搬运并连同其测试：

| 模块                                           | 行数 | 用途                                 |
| ---------------------------------------------- | ---- | ------------------------------------ |
| `src/renderer/lib/streaming-markdown.ts`       | 337  | 流式 Markdown 分块                   |
| `src/renderer/lib/session-tree.ts`             | 328  | 会话树 / 分支折叠逻辑                |
| `src/renderer/lib/format.ts`                   | 357  | 格式化工具                           |
| `src/renderer/lib/errors.ts`                   | 320  | 错误映射                             |
| `src/renderer/lib/messages.ts`                 | 273  | 消息工具                             |
| `src/renderer/lib/keymap.ts`                   | 609  | 快捷键系统                           |
| `src/renderer/lib/remark-autolink-boundary.ts` | 447  | Markdown 边界链接插件                |
| `src/renderer/lib/command-registry.ts`         | 2197 | 斜杠命令注册表（Phase 2 评估后取舍） |

> 关于 Streamdown：目标是"成熟的流式 Markdown 方案"。Phase 1 需做一个**小规模对比验证**（Streamdown 2.8 vs 搬运的 streaming-markdown + react-markdown），以大段代码块 / 表格 / 数学公式下的重解析开销和滚动稳定性为准，择优保留一方，避免两套并存。

### 5.2 移植 —— omp GUI 主进程行为 → Rust

| 模块                                         | 行数     | 去向                      | 说明                                                       |
| -------------------------------------------- | -------- | ------------------------- | ---------------------------------------------------------- |
| `main/sidecar.ts`                            | 894      | `crates/runtime` 监督器   | 移植的是**行为**：崩溃退避、generation、预热接管、会话归属 |
| `main/sidecar-pool.ts`                       | 1150     | 同上                      | 标签页 → 应用内会话槽位                                    |
| `main/event-batcher.ts`                      | 68       | Rust 事件泵               | 16 ms 合批 + delta 过滤                                    |
| `main/session-index.ts` + `session-cache.ts` | 797 + 72 | `crates/runtime` 会话索引 | 容错解析 + 文件监听；属风险 R1，必须隔离                   |
| `main/models-config.ts`                      | 496      | `crates` 配置模块         | 合并式写入；能走 `omp config` 的不走文件                   |
| `shared/approval-prompt.ts`                  | 81       | OMP 适配器审批分类        | 单点化，见风险 R2                                          |

**不移植**：`main/rpc-bridge.ts`、`main/rpc-client.ts` —— 与官方 Rust 客户端职责重合。

### 5.3 借鉴 —— OMP Studio 的设计

| 设计                     | 来源                                         | 在 Minds 中的形态                            |
| ------------------------ | -------------------------------------------- | -------------------------------------------- |
| 无路径工作区 read model  | `workspace-registry.ts`                      | Rust 工作区注册表 + 前端无路径模型           |
| Runtime fail-closed 分类 | `runtime-resolver.ts`                        | Rust Runtime 发现与校验（Phase 0 已起步）    |
| 固定 IPC 通道            | `channels.ts`                                | Tauri 类型化命令 + capability 白名单         |
| 审批回执防重             | `command-arbiter.ts` / `receipt-registry.ts` | Rust 命令仲裁器                              |
| 交互卡片队列             | `InteractionDeck.tsx`                        | 审批 / 提问 / 表单的统一队列 UI              |
| 本地 IPC 安全            | `bridge-auth.ts` 等                          | 进程组 / Job Object 收敛、票据化 PTY         |
| 逐字段校验               | `studio-protocol`                            | Rust 边界 serde 严格解析，未知帧降级而非崩溃 |

### 5.4 放弃

| 来源       | 内容                                                     | 原因                                                          |
| ---------- | -------------------------------------------------------- | ------------------------------------------------------------- |
| OMP Studio | `omp-patch/`（overlay + 4 个 seam 补丁）与 vendored fork | 每次上游发版都要重做，18 份迁移报告即证据；违背"只用官方接口" |
| OMP Studio | 手写 CSS 体系、Electron Host、双语双写、10×7 会话状态机  | 与目标栈不符或过重                                            |
| OMP Studio | `session-archive-reader.ts`（1907 行）                   | 官方 `get_messages_page` 已提供分页                           |
| omp GUI    | Electron 主进程原样保留                                  | Tauri 没有 Node 主进程                                        |
| omp GUI    | `shared/rpc-types.ts` 手工镜像                           | 改用 OMP schema 生成的类型                                    |
| omp GUI    | 自编译闭环 Runtime                                       | 改用官方二进制 + 校验清单                                     |
| omp GUI    | `--omp-*` token 与四语言包                               | 设计语言不同；i18n 策略另定                                   |

## 6. 迁移成本评估

| 层                                | 技术差异                                   | 成本                         | 策略                                       |
| --------------------------------- | ------------------------------------------ | ---------------------------- | ------------------------------------------ |
| 渲染层纯逻辑                      | 无（React 19 / TS）                        | **低**                       | 按需搬运 + 原测试                          |
| 渲染层 UI 组件                    | 设计语言不同                               | **高，但属于新设计而非迁移** | 不搬视觉，只搬交互模式                     |
| Runtime 传输                      | TS → Rust，但官方客户端已覆盖              | **低**                       | vendoring `omp-rpc`                        |
| Host 行为（监督、索引、配置）     | TS → Rust                                  | **中**                       | 逐模块移植，测试先行                       |
| 本地能力（PTY、进程树、窗口效果） | Node API → Rust                            | **中**                       | `portable-pty`、Job Object、Tauri 窗口效果 |
| 打包 / 更新 / 安装器              | electron-builder → Tauri bundler + updater | **中**                       | Phase 3 之后                               |

**总体判断**：不存在"从零开始"的风险 —— Runtime 接入有官方客户端兜底，Host 行为有现成的需求清单与测试来源，前端逻辑可直接搬运。真正的新增工作量是**设计语言的实现**，这本来就是产品差异所在。

## 7. 基线结论

- **代码基线**：omp GUI（栈重合度最高，Runtime 集成走的就是官方 RPC）。
- **设计基线**：OMP Studio（工作区、Runtime 治理、IPC 安全、交互队列）。
- **集成基线**：OMP 官方 RPC + 官方 Rust 客户端，不打补丁。
