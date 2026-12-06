# 技术债务与风险清单

> 分四类：**A** 复用时会继承的债务、**B** OMP 作为底座的平台风险、**C** 目标栈自身风险、**D** Minds 必须主动避免的债务。
> 每条含证据、影响、对策与负责阶段。阶段编号见 [迁移计划](../process/migration-plan.md)。

## A. 复用时会继承的技术债务

| ID  | 债务                         | 证据                                                                                               | 对策                                                                                 | 阶段              |
| --- | ---------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ----------------- |
| A1  | 手工镜像上游协议类型         | omp GUI `src/shared/rpc-types.ts` 3017 行，漂移靠 `check-protocol.ts` 兜底                         | 前端只认 Minds 自有领域类型；OMP wire 类型只存在于 Rust 侧 vendored 客户端与适配器内 | P1                |
| A2  | 多语言包手写镜像             | omp GUI 四种语言各约 5400 行；OMP Studio `zh.ts` 3696 行 / `en.ts` 3691 行，业务代码里双语双写     | 在第一个面向用户的字符串出现之前定下 i18n 方案：类型化 key、单一源文案、按需加载     | P1                |
| A3  | 巨型文件                     | `AppShell.tsx` 3537、`facade.ts` 3537、`WorkbenchCanvas.tsx` 3281 行                               | 文件行数门禁 + 按功能域分层（见 D1）                                                 | P0 起             |
| A4  | 目录平铺靠命名当架构         | omp GUI `src/main` 70+ 文件单层                                                                    | 目录分类规范（`docs/architecture/README.md`）+ 边界检查                              | P0 起，P1 加 lint |
| A5  | a11y 规则整体关闭            | omp GUI `biome.json`（扫描）                                                                       | Biome a11y 推荐规则保持开启；键盘可达作为验收项                                      | P0 起             |
| A6  | 直接解析 OMP 私有文件        | omp GUI `session-index.ts`、`models-config.ts`；OMP Studio 读 `config.yml` / `stats.db` / 会话归档 | 能走 RPC / CLI 的不走文件；必须读文件的，解析容错并隔离在单一模块                    | P1–P4             |
| A7  | 双测试框架、测试依赖构建产物 | OMP Studio `node --test` 与 vitest 并存，`test:built`                                              | 单一 vitest + `cargo test`，测试直接跑源码                                           | P0                |
| A8  | 无标准 lint / format         | OMP Studio 无 ESLint / Biome / Prettier                                                            | Biome + rustfmt + clippy，hooks + CI 强制                                            | P0                |

## B. OMP 作为底座的平台风险

### R1 没有会话列表 API

- **证据**：`rpc-types.ts` 的 107 种帧类型中没有 `list_sessions`，只有按 id / path 的 `switch_session` / `open_session` 和查询占用的 `get_session_lease`。两个参考项目都直接扫描会话文件。
- **影响**：Minds 的会话历史列表必须自己索引 `~/.omp/agent/sessions/`，而 JSONL 是版本化私有格式。
- **对策**：(1) 索引逻辑隔离在 `crates/runtime` 单一模块，只读头部与轻量元数据，解析全程容错，任何畸形行只降级不报错；(2) 用锁定版本的真实样本做契约测试；(3) 向上游提 `list_sessions` / `get_recent_sessions` RPC 的议题或 PR，API 落地后删除索引实现。

### R2 工具审批是文本契约

- **证据**：`docs/approval-mode.md`：RPC 宿主拿到的是 `select`，标题为 `Allow tool: <name>` 加详情行。omp GUI 的 `approval-prompt.ts` 即按此前缀识别。
- **影响**：上游改一个字，审批对话框就静默失效，工具在无人应答时失败。
- **对策**：(1) 分类逻辑只在 OMP 适配器的**一个模块**里，UI 不接触原始帧；(2) 用 `tool_execution_*` 事件与待决工具调用做**二次关联**：标题里的工具名必须与一个挂起的工具调用对得上，对不上时按"未知询问"兜底展示而不是丢弃；(3) 契约测试用真实 Runtime 复现审批帧；(4) 可选：向上游提议带能力位的类型化审批帧。

### R3 上游发版极快，协议持续演进

- **证据**：OMP 19.4.6 当日发布；omp GUI 1–4 天一版；OMP Studio 每次升级都要写迁移报告。
- **影响**：字段增删、语义微调随时可能发生。
- **对策**：(1) Runtime 版本与 vendored 客户端**成对锁定**，升级是一个显式动作；(2) 依赖 `ready` 帧的能力位做特性开关，不硬编码版本号判断；(3) 未知帧与未知字段一律容忍；(4) 维护一个受支持版本区间并在 CI 里跑协议冒烟。

### R4 官方 Rust 客户端尚年轻

- **证据**：`sdk/rust/omp-rpc` 版本 0.1.0、`publish = false`、阻塞式、无 async runtime。
- **影响**：拿不到 crates.io 更新，需要自己 vendoring 和维护；阻塞模型要自己接 async。
- **对策**：作为**不改动的第三方代码**整体 vendoring 到 `crates/vendor/omp-rpc`，记录来源 commit；阻塞客户端每个会话独占一个线程，经 channel 桥接到 Tauri 的 async 世界；跟随上游 `gen:rpc` 重新生成而非手改 `wire.rs`。

### R5 会话存储是版本化私有格式

- **证据**：`docs/session.md` 是"会话表示与迁移的事实来源"，含 `CURRENT_SESSION_VERSION` 与迁移逻辑。
- **影响**：直接解析可能在升级后失效。
- **对策**：读取一律走 RPC；只读不改；不把会话文件当数据库用。

### R6 默认审批模式是 `yolo`

- **证据**：`approval-mode.md` 模式表，`yolo (default)` 对 read / write / exec 全部自动放行。
- **影响**：若 Minds 原样继承默认值，桌面用户在不知情下拥有一个全自动放行的 Agent。
- **对策**：首次启动显式让用户选择审批模式，并在界面上常驻显示当前模式；选择通过 `--approval-mode` 启动参数生效，不写用户全局配置。**Minds 不替用户放行，也不偷偷收紧。**

### R7 无 UI 时 fail-closed，且 `form` 可能无限阻塞

- **证据**：`docs/rpc.md`：没有交互 UI 时需审批的工具直接失败；`ask` 表单在 plan mode 下无超时，宿主不回答会一直阻塞。
- **影响**：宿主若漏实现某种 UI 请求，会话会卡死或工具静默失败。
- **对策**：适配器对 `select` / `confirm` / `input` / `editor` / `ask` / `form` 全部实现处理器，未识别的请求一律返回 cancel 并上报诊断，绝不悬挂。

### R8 宿主 UI 之外的 MCP 认证无通道

- **证据**：`docs/rpc.md`：MCP 认证挑战在 RPC 模式下没有 UI 处理器。
- **影响**：需要 OAuth 的 MCP 服务器无法在 Minds 内完成认证。
- **对策**：Phase 4 评估；必要时引导用户在终端完成一次认证，界面给出明确说明。

## C. 目标栈自身风险

| ID  | 风险                                                     | 对策                                                                                   | 阶段      |
| --- | -------------------------------------------------------- | -------------------------------------------------------------------------------------- | --------- |
| C1  | Tauri 没有 Node 主进程，主进程逻辑全部换语言             | 逻辑下沉到不依赖 tauri 的 `crates/*`，纯函数可单测；Tauri 层只做装配                   | P0 起     |
| C2  | Windows 下 Runtime 子进程树收尾                          | Job Object（参考 OMP Studio `windows-job-object.ts`）；Unix 用进程组（官方客户端已做） | P1        |
| C3  | 三个 WebView（WebView2 / WKWebView / WebKitGTK）渲染差异 | Glass 效果分级降级，逐项 `@supports` 探测                                              | P0 起分批 |
| C4  | 较新工具链（TypeScript 7、Vite 8、shadcn 4）兼容性       | Phase 0 实测，见 [工作日志](../process/work-log.md)                                    | P0        |
| C5  | Rust PTY（`portable-pty`）与 xterm.js 对接               | 独立 spike，不阻塞主流程                                                               | P3        |
| C6  | Monaco 体积与首屏                                        | 按需懒加载，仅在工作台面板挂载                                                         | P3        |

## D. Minds 必须主动避免的债务（规范）

| ID  | 规则                                                                               | 落实方式                                                              |
| --- | ---------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| D1  | 单文件不超过 400 行，单组件只做一件事                                              | Biome 行数门禁（P1 接入）；评审标准                                   |
| D2  | 禁止 `any`；边界处必须校验未知输入                                                 | `biome.json` `noExplicitAny: error`；TS `noUncheckedIndexedAccess`    |
| D3  | 依赖只能向内：`apps` → `packages` → 无；OMP 相关符号不得出现在 `packages` 与 UI 中 | 架构 lint（P1 接入 dependency-cruiser 规则）                          |
| D4  | 不 patch OMP，不维护 fork                                                          | ADR-0001                                                              |
| D5  | 不直接改写 `~/.omp` 文件语义                                                       | ADR-0001；写入一律合并式并保留未知字段                                |
| D6  | 新逻辑必须带测试；bug 修复先写复现测试                                             | `check:all` 为合并前置                                                |
| D7  | 研究结论、决策、计划入库                                                           | `docs/research`、`docs/process/adr`、`docs/process/migration-plan.md` |
| D8  | 文档与代码同步                                                                     | 变更架构时同步更新 `docs/architecture`                                |

## E. 环境事实

| 事实                                                       | 影响                                                  |
| ---------------------------------------------------------- | ----------------------------------------------------- |
| 开发机未安装 `omp`，不存在 `~/.omp`                        | Phase 1 开始前需安装 Runtime 并配置至少一个 Provider  |
| Rust stable 1.98.1 (MSVC)、VS2019 C++ 工具链、WebView2 158 | Tauri 2 可在本机编译                                  |
| 全局 git 未配置身份                                        | 已在仓库级配置，见 [工作日志](../process/work-log.md) |
