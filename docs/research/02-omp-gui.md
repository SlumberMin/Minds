# omp GUI 分析

> 研究对象：<https://github.com/nornzach/oh-my-pi-gui> · 基线 `3775e09`（2026-12-06）· 版本 **1.4.0** · 许可证 **MIT**
>
> 核实说明：标 **✔** 的结论已由主会话直接读源码核实；其余为自动化扫描结果，数字为近似值。

## 1. 定位

"Desktop GUI for the omp coding agent"。定位是 **omp 的桌面聊天客户端**：每个标签页一个 agent 会话，围绕对话、会话历史、模型配置做深。作者同时维护一个 OMP fork（`nornzach/oh-my-pi`），GUI 内嵌自己编译的 Runtime。

## 2. 技术栈 ✔

| 类别          | 选型                                                                                                           |
| ------------- | -------------------------------------------------------------------------------------------------------------- |
| 外壳          | Electron **36.9.5** + electron-builder ^26                                                                     |
| 前端          | React **^19**，无路由库                                                                                        |
| 状态          | **Zustand ^5**（vanilla `createStore` + 作用域 hook，约 63 个 store 文件）                                     |
| 样式          | **Tailwind v4**（`@tailwindcss/vite`）+ 自研 `--omp-*` 设计 token ✔                                            |
| 编辑器 / 终端 | CodeMirror 6 / `@xterm/xterm` ^5.5                                                                             |
| Markdown      | react-markdown ^10 + remark-gfm / math / cjk-friendly + rehype-katex / raw / sanitize + mermaid + highlight.js |
| 构建          | electron-vite ^3 + Vite ^6，**Bun** 管理依赖与脚本                                                             |
| 质量          | TypeScript strict、**Biome ^2.5**、Vitest ^3、Playwright ^1.50                                                 |

**与 Minds 目标栈的重合度很高**：React 19、Tailwind v4、Zustand、Bun、Biome、Vite 全部一致。差异只在 Electron → Tauri、自研 token → shadcn/ui、Vite 6 → 8。

## 3. 目录结构 ✔

```
src/
├── main/        Electron 主进程，约 70 个模块平铺
│   ├── sidecar.ts (894)  sidecar-pool.ts (1150)     Runtime 进程生命周期
│   ├── rpc-bridge.ts (172)  rpc-client.ts (75)  event-batcher.ts (68)
│   ├── session-index.ts (797)  session-cache.ts (72)
│   ├── models-config.ts (496)
│   ├── ipc.ts / window / tray / menu / shortcuts / updater / deep-link …
│   ├── scheduler/        定时任务
│   ├── bot-host/  local-bot/   omp Bots 宿主
├── preload/index.ts (584)   单一 window.omp API
├── renderer/     UI
│   ├── components/{chat,layout,panels,settings,agents,bots,tools,stats,tasks,dialogs,common}
│   ├── stores/  lib/  locales/{en,zh,ru,th}  styles/
└── shared/       rpc-types.ts (3017)  ipc-types.ts (2019)  approval-prompt.ts …
```

规模 ✔：954 个 TS/TSX 文件、302 个测试文件、约 21.7 万行（含四种语言包，各约 5400 行）。

## 4. Runtime 集成 ✔

### 4.1 获取 Runtime

`sidecar-source.json` 记录内嵌二进制对应的 OMP 源 commit（`731cbae`，扫描结论对应 19.4.4）。`scripts/build-bundled-omp.ts` 用 OMP monorepo 的编译器把 coding-agent 编成单文件并嵌入原生 addon。**打包后的应用绝不回退到系统 omp**（闭环）。代价：仓库必须嵌在 OMP monorepo 的 `packages/gui/` 下才能构建。

### 4.2 启动参数（`src/main/sidecar.ts`）

```
omp --mode rpc-ui
    --session <path> | --no-auto-resume [--preset <name>]
    [--model @default] [--chat] [运行策略 flags] [用户 flags（经拒绝名单过滤）]
env: PI_RPC_EMIT_TITLE=1  PI_NO_PTY=1  PI_NOTIFICATIONS=off
cwd: 工作区目录
```

值得沿用的细节：

- 代码控制的参数与用户可控参数分离，用户参数经**拒绝名单过滤**后追加，避免覆盖程序关键开关；
- 环境变量显式关闭 PTY 与系统通知，开启标题事件；
- 源码模式可用 Bun 直接跑 OMP 源码做联调。

### 4.3 进程模型（扫描结论）

每个标签页一个 `SidecarManager`，一整套生命周期工程：

- 崩溃循环保护（3 次指数退避）；
- generation 计数器，丢弃僵尸进程迟到的 `ready`；
- 预热备用进程，用 `switch_session` 接管，免冷启动；
- 会话归属表，防止两个标签页 attach 同一会话；
- 按请求 id 把审批响应路由回发起的标签页；
- `set_event_filter { messageUpdates: "delta" }` + 16 ms 事件合批。

### 4.4 传输层（`rpc-bridge.ts` ✔）

NDJSON 行解析 + v2 分片重组（chunkId / index / count / byteLength 校验，拒绝交错序列），协议协商条件是 `supportedProtocolVersions` 含 2 且两个上限与常量一致。**这部分与 OMP 官方 Rust 客户端的 `frame.rs` 职责完全重合，Minds 无需移植。**

## 5. 核心功能实现

| 功能            | 实现                                                                                                             | 评价                                                          |
| --------------- | ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| 会话列表        | `session-index.ts` 用 chokidar 监听会话 JSONL，头尾各 32 KB 抽样解析标题与状态，LRU 按 `mtime:size` 签名缓存     | 工程上扎实，但**直接解析 OMP 私有格式**（扫描结论）           |
| 会话切换        | `switch_session` RPC 或预热进程接管                                                                              | 正道                                                          |
| Provider 管理   | `models-config.ts` 直接读写 `models.yml`，**合并式写入并保留未渲染字段**，防手写配置丢失                         | 行为值得保留，实现需迁到 Rust                                 |
| 流式 Markdown   | `renderer/lib/streaming-markdown.ts`（337 行）✔：把增长中的文本切成**不可变稳定块 + 可变尾块**，稳定块只解析一次 | 纯 TS、零 Electron 依赖，**可直接复用**                       |
| 工具调用展示    | 工具阶段折叠为 ExecutionGroup，diff / read / bash 等专用渲染器（21 个，TUI 有 32 个）                            | 项目自评有差距                                                |
| 审批            | `shared/approval-prompt.ts` ✔：以标题前缀 `Allow tool: ` + 选项尾项 `Deny` 识别审批请求                          | 逻辑正确，但契约脆弱（见 [05](05-tech-debt-and-risks.md#r2)） |
| 主题            | 119 个 `--omp-*` token；具名主题整体覆盖到 `<html>`，"system" 走媒体查询保持样式表驱动（扫描结论）               | token 清单可作主题覆盖面的 checklist                          |
| 定时任务 / Bots | `scheduler/`、`bot-host/`、`local-bot/`                                                                          | 定时任务遇到审批一律拒绝                                      | 后期参考 |

## 6. 工程质量

**优点**

- Biome + `tsc --noEmit` + Vitest（302 个测试文件）+ 14 个 Playwright Electron e2e ✔；
- e2e 使用**合成 sidecar fixture**（`e2e/sidecar-fixture.ts` ✔）：无凭证、隔离 HOME，不需要真实模型即可跑通整个 UI；
- 自建质量工具：`scripts/check-protocol.ts`（对上游 RPC 源码做编译期契约校验）、`check-main-bundle.ts`、`lint-surfaces.mjs`（设计 token 纪律）✔。

**问题**

- `shared/rpc-types.ts` 3017 行是**手工镜像**上游协议，漂移只能靠脚本兜底；
- 审批识别依赖英文字符串；
- 四种语言包手写镜像，每种约 5400 行；
- 主进程 70+ 文件单层平铺，靠命名当架构；
- Biome 配置整体关闭 a11y 规则、允许数组 index 作 key（扫描结论）。

## 7. 维护状态 ✔

最后提交 2026-12-06（分析当日）。版本从 0.9.31（10-28）到 1.4.0（12-06），**1–4 天一个版本**，单人驱动、非常活跃。活跃意味着上游接口变化快，Minds 必须锁定 Runtime 版本并做契约测试。

## 8. 对 Minds 的价值

omp GUI 是**渲染层与 Runtime 集成行为的最佳渐进迁移基线**：

1. 前端栈几乎完全重合，`renderer/lib` 下大量纯逻辑模块可原样搬运；
2. sidecar 生命周期的每个机制都对应一个真实修过的缺陷，是现成的需求清单与测试用例来源；
3. 它踩过的坑（手工镜像协议、文本契约、语言包、平铺目录）正是 Minds 要在工程规范里避免的。
