# OMP Studio 分析

> 研究对象：<https://github.com/the-snowpear/omp-studio> · 基线 `1198e2d`（2026-12-04）· 版本 **0.2.14** · 许可证 **MIT**
>
> 核实说明：标 **✔** 的结论已由主会话直接读源码核实；其余为自动化扫描结果，数字为近似值。

## 1. 定位

"Desktop GUI and arrangeable workbench for oh-my-pi"。它不是一个聊天客户端，而是 **可编排的工作台**：无限画布、托管浏览器、Git、终端、文件查看、远程主机（WSL / SSH）、安装器与签名更新一应俱全。在产品形态上，它与 Minds 的目标最接近。

## 2. 技术栈 ✔

| 类别          | 选型                                                                                                      |
| ------------- | --------------------------------------------------------------------------------------------------------- |
| 外壳          | Electron **^43.8.8**，另有纯 Web 工作台（同一套 renderer）                                                |
| 前端          | React **^19.1** + Vite ^6.4                                                                               |
| 状态          | **无状态库**：自研 `useReducer` 全局 reducer + 类 store                                                   |
| 样式          | **手写原生 CSS**（tokens / base / components / motion + GPU 性能分层），无 Tailwind                       |
| 编辑器 / 终端 | CodeMirror 6 / `@xterm/xterm` ^6 + node-pty                                                               |
| 其他          | `@xyflow/react`（画布）、three.js、pdf.js、mermaid、react-markdown                                        |
| 依赖管理      | **npm** workspaces，Node ≥ 22                                                                             |
| TypeScript    | **极严**：`strict` + `noUncheckedIndexedAccess` + `exactOptionalPropertyTypes` + `verbatimModuleSyntax` ✔ |

规模 ✔：1540 个 TS/TSX 文件、533 个测试文件、约 25.5 万行（不含测试）。

## 3. 目录结构 ✔

```
apps/
├── desktop/     Electron 主进程，约 190 个 src 文件（chrome-*、remote/、安装器逻辑）
└── renderer/    全部 UI（workbench、conversation、canvas、browser、git、terminal…）
packages/        12 个 @omp-studio/* 包，分层清晰
├── studio-protocol/     类型化协议 + 帧编解码 + 逐字段校验
├── client-contract/     客户端语义契约
├── client/              StudioClient 状态层
├── studio-host/         Host 后端核心（50+ 模块）
├── host-client-api/     对 OMP 配置 / 模型 / Agent 的适配层
├── transport-desktop/   固定命名 IPC 通道
├── transport-web/  platform*/  runtime-installer/  testkit/
omp-patch/       对上游 OMP 的受控补丁边界
catalog/         生成的模型目录快照
packaging/       NSIS / WebView2 安装器、签名
doc/ docs/       设计文档与迁移报告
ui_reference/    静态 HTML 原型
```

## 4. 与 OMP 的集成方式：给 Runtime 打补丁 ✔

这是 OMP Studio 与 Minds 最根本的分歧点。

| 层       | 内容                                                                                                                                            |
| -------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| 锁定上游 | `omp-patch/upstream.json`：`can1357/oh-my-pi` **v19.2.1** @ `b55cd1b`，以 git submodule 引入                                                    |
| Overlay  | 上游完全没有的新文件：`packages/coding-agent/src/studio/**`                                                                                     |
| Seam     | **4 个补丁**（CLI 入口 / 会话运行时 / 模式与暂停 / 扩展点），是唯一允许改动上游文件的方式，且只能由 `omp:patches:regen` 生成，禁止手写 `.patch` |
| 产物     | `omp.exe --mode studio-host`，经本地 Bridge RPC 对接                                                                                            |

设计上非常克制、治理非常严格，但代价写在仓库里：`docs/migrations/` 下有 **18 份 OMP 升级迁移报告** ✔（18.1.18 → 19.2.1），每次上游发版都要重新套用 overlay、重生成补丁、写迁移报告，且始终落后上游若干版本（分析当日上游 19.4.6，Studio 锁在 19.2.1）。

它的 Host 还有第二条链路：对配置、登录等一次性操作直接 spawn `omp --mode rpc`，并直读 OMP 的 `config.yml`、`stats.db` 等私有文件（扫描结论）。

## 5. 核心功能实现

| 功能                           | 实现                                                                                                                                                                                             | 对 Minds 的意义                       |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------- |
| **Workspace**                  | `studio-host/src/workspace-registry.ts`（275 行）✔：Host 独占持久注册表，原子写入；**规范化路径永不出现在 client 契约 / 传输层 / renderer**，边界处映射为无路径 read model                       | 设计值得照搬                          |
| **Agent 管理**                 | 文件即定义：项目 `.omp/agents/*.md`、用户 `~/.omp/agent/agents/*.md`，Markdown + frontmatter 校验；UI 有 AgentHub / AgentSwitcher / SubagentsPanel                                               | 与 OMP 官方模型一致，参考价值高       |
| **会话**                       | Host 拥有 10 态驻留 × 7 态执行的状态机 + lease（扫描结论）；`session-archive-reader.ts`（1907 行）✔ 直接读会话归档：gzip 流式分页、HMAC 游标、缓存预算                                           | 状态机过重；归档直读可用 RPC 分页替代 |
| **交互（审批 / 提问 / 表单）** | `apps/renderer/src/InteractionDeck.tsx`（396 行）✔：ApprovalCard / AskCard / FormCard + 排队导航 + 失败重试；Host 侧 `command-arbiter` + `receipt-registry` 回执防重                             | UI 模式值得参考                       |
| **Runtime 治理**               | `studio-host/src/runtime-resolver.ts`（1047 行）✔：候选 Runtime 分类为 managed / compatible-system / limited-system / rejected，**fail-closed**，哈希校验 + 探针冒烟，不信任文件名或 `--version` | 框架值得移植到 Rust                   |
| **本地安全**                   | `bridge-auth.ts`（145）挑战响应认证、`socket-paths.ts`（138）Windows ACL、`pty-ticket.ts`（135）票据化 PTY、`windows-job-object.ts` 进程树收敛                                                   | 成熟的本地 IPC 安全设计               |
| **IPC**                        | `transport-desktop/src/channels.ts`（69 行）✔：固定命名通道，**没有通用 `invoke(channel, payload)` 逃生舱**                                                                                      | 与 Tauri capability 模型契合          |

## 6. 工程质量

**优点**

- TS 最严档配置；全仓 `any` 约 54 处（扫描结论）；
- 12 个 package 边界清晰，协议层带逐字段校验（`validation.ts` / `*-validation.ts` ✔）；
- 533 个测试文件，另有性能门禁与架构检查脚本 `scripts/check.mjs`（365 行）✔。

**问题 ✔**

- 巨型文件：`workbench/AppShell.tsx` 3537 行、`host-client-api/src/facade.ts` 3537 行、`workbench/WorkbenchCanvas.tsx` 3281 行；
- 双语文案深度耦合：`i18n/locales/zh.ts` 3696 行、`en.ts` 3691 行，Host 消息在业务代码里 `hostText(zh, en)` 双写（扫描结论）；
- 无 ESLint / Biome / Prettier，质量全靠自研脚本；
- 对 OMP 私有结构强耦合，升级成本高；
- 会话状态机机制复杂度超出表面需求。

## 7. 维护状态 ✔

最后提交 2026-12-04。CHANGELOG 33 个版本，约 3 天一版，小团队驱动，非常活跃。有官网、CI 徽章、中英文 README。

## 8. 对 Minds 的价值

omp-studio **不适合作为代码迁移基线**（Electron + Node Host + 手写 CSS + 无状态库，且依赖打补丁的 Runtime），但它是**设计参考的金矿**：

1. 产品形态上最接近 "One Workspace. Many Minds."，其功能面是 Minds 路线图的参照；
2. "不打补丁就做不出来"的功能并不存在 —— 它打补丁主要是为了性能与暂停 / 恢复这类宿主控制；Minds 应先验证官方 RPC 是否已覆盖，再决定取舍；
3. Workspace 无路径 read model、Runtime fail-closed 分类、固定 IPC 通道、审批回执防重，这四个设计应直接吸收进 Minds 的架构。
