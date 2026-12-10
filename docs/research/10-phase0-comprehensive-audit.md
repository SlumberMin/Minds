# Phase 0：Minds 全面审计报告

> 2026-12-10 · 基于 `main@422196c` 的全量源码、文档、测试、CI 审查。
> 四条审计线并行：项目结构（65 文档 / 9 脚本 / 2 CI workflow）、Rust crate（10 成员 / 62 `.rs`）、前端（10 feature / 214 源文件 / 51 测试）、文档与设计（15 ADR / 27 研究文档）。

---

## 1. 当前架构总览

```
┌─────────────────────────────────────────────────────────────┐
│  Tauri 2 Window (main) + Glass Overlay Window (Windows)     │
├─────────────────────────────────────────────────────────────┤
│  React 渲染层  apps/desktop/src/                            │
│  ├── features/  (10 域：conversation, settings, workspace,  │
│  │               shell, palette, sessions, setup, engine,   │
│  │               glass, onboarding)                         │
│  ├── bridge/    (18 模块，~50 Tauri IPC 封装)               │
│  └── components/ (13 共享布局组件)                           │
├─────────────────────────────────────────────────────────────┤
│  @minds/runtime-contract  ←→  minds-runtime (domain.rs)     │
│  (共享领域类型，双向 fixture 校验)                            │
├─────────────────────────────────────────────────────────────┤
│  Rust 领域层  crates/                                       │
│  ├── runtime/         领域核心 + Adapter trait + Supervisor  │
│  ├── runtime-omp/     OMP 协议适配器（唯一知道 wire 格式的） │
│  ├── runtime-synthetic/  脚本化测试运行时                    │
│  ├── git/             只读 Git 检查                         │
│  ├── workspace/       工作区注册 + 文件树 + 检查点           │
│  ├── terminal/        PTY 终端会话                          │
│  ├── glass-broker/    原生玻璃面单例进程 (Win)               │
│  ├── glass-host/      Win32 窗口准备 (3 函数, 唯一 unsafe)  │
│  └── vendor/omp-rpc/  官方 OMP Rust 客户端 (字节级一致)     │
├─────────────────────────────────────────────────────────────┤
│  minds-desktop (Tauri 装配)  68 命令，无业务逻辑            │
└─────────────────────────────────────────────────────────────┘
```

**架构规则执行情况（源码验证）：**

| 规则 | 状态 |
|---|---|
| `@tauri-apps/api` 只在 `bridge/` | ✅ 20 文件全在 bridge/ |
| OMP wire 类型不进入 UI/packages | ✅ features/ 和 packages/ 零出现 |
| `unsafe_code = "forbid"` 全 workspace | ✅ 仅 glass-host (3 函数) 和 vendor 例外 |
| 前端文件 ≤ 400 行 | ✅ 最大 composer.tsx 399 行 |
| IPC 响应零 `any` | ✅ 全部 `unknown` + 逐字段校验 |
| TODO/FIXME/HACK | ✅ Rust 和 TypeScript 均为零 |

---

## 2. 已实现功能（成熟度评级）

### 完全成熟（可停止投入）

| 模块 | 证据 |
|---|---|
| **Runtime Adapter 抽象** | `minds-runtime` 4651 行，100+ 测试，Adapter trait + Supervisor + EventPump + 背压 + 崩溃恢复 + 代际计数。错误类型严格枚举。 |
| **OMP 协议适配** | `minds-runtime-omp` 7757 行，14 模块，180+ 测试，7 集成测试文件。覆盖 OMP 全部命令（prompt/steer/abort/navigate/fork/rename/switch/login/answer）。 |
| **会话状态机** | `conversation-state.ts` 纯 reducer 处理 14 种事件，18 个测试文件。会话恢复、webview 重载接管、离线历史回放全部实现。 |
| **审批裁决宿主化** | ADR-0012 落地。路径规则 + 生命周期 Hook + 预设/自定义规则表。23 测试。 |
| **设计系统基础** | 三层 token（primitive → semantic → component）、OKLCH 色彩、8 级字阶、玻璃三档材质、motion token 全套。CI 门禁（design-lint / token-drift / contrast）全绿。 |
| **IPC 边界防御** | bridge/ 18 模块，~50 命令全部 `unknown` → 逐字段校验 → 带路径错误信息。零 `any`，零 `as` 强转。 |
| **CI/CD 门禁** | 4 作业（web / rust / app / smoke），3 平台，自定义架构 lint + 设计 lint + runtime-lock 校验。Release workflow 含 SHA-256 清单。 |
| **设置面板** | 36 文件 / 12 测试。覆盖模型/提供商/MCP/审批/路径规则/Hook/Agent/Skill/诊断/人格/外观/通用。 |
| **命令面板** | 模糊搜索 + 最近使用追踪 + 动态命令生成。2 测试。 |
| **工作区安全模型** | 不透明 ID + 相对路径 + `..` 拒绝 + 符号链接包含检查 + 5000 条目上限 + 文件检查点。36 测试。 |

### 功能完整但可继续打磨

| 模块 | 现状 | 可改进方向 |
|---|---|---|
| **对话 UI** | 自定义流式 Markdown 解析器（零依赖）、工具调用渲染、交互卡片（审批/表单/提问）、子代理面板、用量面板 | 消息列表未虚拟化（长对话性能） |
| **工作区 UI** | Monaco 编辑器 + xterm 终端 + Git 面板 + Diff 查看 + 检查点恢复 + 分支切换 | 文件树未虚拟化（大项目性能） |
| **原生玻璃面** | D3D11 上游集成 + Glass Broker 进程 + 4 级降级（Native → Vibrancy → CSS → reduced-motion） | 多显示器 / 混合 DPI / HDR 验证待真机 |
| **会话管理** | 列表 / 搜索 / 分支树可视化 / 分叉 / 重命名 / 删除 / 全文搜索 | 会话分组逻辑简单（按时间） |
| **引擎检测与下载** | 发现 / 版本探测 / 下载 / 校验 / 试运行 | 托管下载路径部分完成 |

---

## 3. 未实现功能

### 迁移计划中明确标记为未完成

| 阶段 | 项目 | 说明 |
|---|---|---|
| Phase 3.8 | 人格 / 记忆分层 | 人格定制文件结构已完成（6 层），但未与会话上下文编译器集成 |
| Phase 3.9 | 场景入口 | 未开始 |
| Phase 3.10 | 共享宿主工具 | 未开始 |
| Phase 4.10 | Skill 渐进展示与自产出 | 未开始 |
| Phase 5 | 工作流编排 | 完全未开始 |
| Phase 5 | 第二 Runtime Adapter | 完全未开始（架构已预留 trait） |
| Phase 5 | 自动更新 | Tauri Updater 未接入 |
| R1 | 代码签名 | Windows / macOS 均未签名 |
| R7 | 最小尺寸 / 溢出验收 | 高 DPI 多屏已接受，键盘布局待验证 |

### 优化计划中提到但项目尚未涉及的领域

| 领域 | 当前状态 | 评估 |
|---|---|---|
| Agent Trace / 执行时间线 | 无 | **高优先级缺口**——当前只有 usage 面板的 token 统计，无结构化执行追踪 |
| 后台任务 / 持久化执行 | 无 | 任务生命周期绑定在对话窗口 |
| Capability Center | 分散在各处 | MCP / Skill / Agent / Hook 各有管理 UI，但无统一注册表 |
| Model Router | 无 | 只有手动切换模型，无 fallback / 路由 / 预算控制 |
| Context Compiler | 无 | 无 Repo Map / AST 索引 / 上下文压缩 |
| Computer Use | 无 | 无浏览器自动化 / 桌面自动化 |
| 响应式布局 | 设计文档定义了 4 断点 | CSS 仅 8 处 `@media`，是最大的设计-代码差距 |

---

## 4. 半成品功能

| 模块 | 现状 | 缺什么 |
|---|---|---|
| **`minds-git` crate** | 单 `lib.rs`，11 测试 | 提供正确抽象但实现薄；前端 git-panel 功能比 crate 暴露的更丰富 |
| **`minds-terminal` crate** | 单文件包装 `portable-pty` | 10 测试，功能可用但无高级特性（多路复用、持久化、命令记录） |
| **`onboarding` feature** | 单 `welcome-tour.tsx` | 无 model 层，无进度追踪，无个性化 |
| **托管运行时下载** | 迁移计划标记完成 | 下载本身可用，但管理路径未完全实现 |
| **5 个 ADR 状态** | 0003/0004/0005/0007/0011 标 "Proposed" | 决策已实施，应更新为 "Accepted" |

---

## 5. 架构问题

**无重大架构缺陷。** 当前架构干净、分层清晰、依赖方向正确。以下是值得关注的点：

| 问题 | 严重度 | 说明 |
|---|---|---|
| **消息列表未虚拟化** | 中 | 长对话（数百条消息）全量渲染。conversation reducer 每次事件创建新数组（`slice()` / spread），对大 transcript 有 O(n) 开销 |
| **文件树未虚拟化** | 中 | 大项目（数千文件）可能卡顿 |
| **单一 Runtime Adapter 实例** | 低 | 架构预留了 trait，但当前只有一个 OMP 实例。多 Runtime 并行需要扩展 Session Manager |
| **无 API 文档** | 低 | bridge IPC 接口、runtime-contract API、Rust crate 公共接口均无文档 |
| **响应式布局缺失** | 中 | 设计文档定义 4 断点，代码几乎无 `@media`。小窗口体验未优化 |

---

## 6. 代码质量

**异常优秀。** 具体数据：

| 指标 | 结果 |
|---|---|
| Rust 测试 | ~536 测试函数（467 in crates/ + 69 in apps/） |
| TypeScript 测试 | 51 测试文件 |
| `any` 使用 | 零 |
| TODO/FIXME/HACK | 零 |
| `unsafe` | 仅 glass-host 3 个 Win32 调用 + vendor（上游代码） |
| 错误处理 | 全 workspace 严格类型枚举，无 `anyhow` / `String`-as-error |
| 文件长度 | 最大 399 行（400 行门禁） |
| IPC 防御 | 100% `unknown` → 逐字段校验 → 带路径错误 |

---

## 7. 技术债务

**来源：`docs/research/05-tech-debt-and-risks.md` 的 8 项继承债务 + 审计新发现。**

| 编号 | 债务 | 状态 |
|---|---|---|
| A1 | Electron → Rust 宿主迁移 | ✅ 已偿清 |
| A2 | OMP wire 类型隔离 | ✅ 已偿清（CI 门禁强制执行） |
| A3 | 前端状态管理迁移到 Zustand | ✅ 已偿清 |
| A4 | 设计系统 token 化 | ✅ 已偿清（CI 门禁强制执行） |
| A5-A8 | 其他继承债务 | ✅ 基本偿清 |
| **新发现 D1** | 消息列表未虚拟化 | 长对话时可能成为性能瓶颈 |
| **新发现 D2** | 无结构化执行追踪（Trace） | 调试和成本分析困难 |
| **新发现 D3** | 响应式布局未实现 | 设计-代码差距 |
| **新发现 D4** | 5 个 ADR 状态未更新 | 文档一致性 |

---

## 8. 性能问题

| 关注点 | 现状 | 影响 |
|---|---|---|
| 消息列表渲染 | 全量渲染，无虚拟化 | 长对话（>200 条）可能掉帧 |
| 文件树渲染 | 全量渲染，有懒加载 | 大项目（>5000 文件）可能卡顿 |
| conversation reducer | 每次事件 `slice()` + spread | O(n) 数组拷贝，n = 消息数 |
| 入口包体积 | Monaco + xterm 已 lazy-load | 已优化 |
| Rust 编译 | 需 `CARGO_BUILD_JOBS=1` 避免页面文件不足 | 环境限制，非代码问题 |

**无实测数据支撑的性能声明。** 上述为架构层面的潜在风险，需要 profiling 确认。

---

## 9. 安全问题

| 方面 | 评估 |
|---|---|
| 工作区逃逸 | ✅ 严格防御：相对路径 + 包含检查 + 符号链接检测 + 条目上限 |
| IPC 注入 | ✅ 类型化命令 + 逐字段校验 |
| CSP | ✅ ADR-0009 已落地 |
| 审批模型 | ✅ 宿主裁决，6 级权限（允许/禁止/每次询问/会话允许/项目允许/永久允许） |
| 代码签名 | ⚠️ 未签名（R1），安装包可被篡改 |
| 遥测 | ✅ 无遥测，文档明确声明 |
| 密钥处理 | ✅ 不保存 API key，日志脱敏 |

---

## 10. 文档问题

| 问题 | 严重度 |
|---|---|
| 5 个 ADR 状态为 "Proposed" 但决策已实施 | 低 |
| 无 API 文档（bridge / runtime-contract / Rust crate） | 低 |
| 无开发者环境搭建指南（超出 README quick-start） | 低 |
| `implementation-notes.md` §12 说托管下载 "未实现"，但迁移计划标记完成 | 低——文档间轻微不同步 |
| 无测试策略文档 | 低 |
| 无 CHANGELOG | 低 |

**文档总体成熟度：8.5/10。** 研究深度 exceptional（27 研究文档 / 55+ 参考项目 / 19 harness 机制分析）。

---

## 最终回答

### Minds 目前最薄弱的地方是什么？

1. **Agent Trace / 执行可观测性** —— 完全没有结构化执行追踪。调试问题只能看日志，无法回溯工具调用链、token 消耗、审批时间线。
2. **响应式布局** —— 设计文档定义了 4 个断点，CSS 几乎没有 `@media`。小窗口和不同 DPI 体验未优化。
3. **后台任务 / 持久化执行** —— 任务生命周期绑定在对话窗口，关闭即丢失。

### 哪些能力已经足够成熟，不应该再投入？

- Runtime Adapter 抽象 + OMP 适配（536 测试，零债务）
- 审批裁决宿主化（ADR-0012 完整落地）
- 设计系统 token 基础（CI 门禁强制）
- IPC 边界防御（零 `any`，100% 校验）
- 工作区安全模型（36 测试，多层防御）
- CI/CD 门禁体系（4 作业 + 自定义 lint）

### 哪些模块应该直接复用成熟项目？

| 领域 | 推荐来源 | 理由 |
|---|---|---|
| 执行追踪 | OpenTelemetry GenAI 语义约定 | 行业标准，不需要自己设计 span 模型 |
| 虚拟化列表 | `@tanstack/virtual` 或类似 | 成熟方案，不需要自己写 |
| 自动更新 | Tauri Updater 官方插件 | 官方支持，不需要自己实现 |
| AST / 代码索引 | tree-sitter + ast-grep | 已有成熟生态 |
| 上下文压缩 | LLMLingua | 微软维护，效果验证充分 |

### 哪些模块必须自己掌握核心实现？

- **Runtime Adapter trait + Supervisor** —— 这是 Minds 的核心抽象，不能外包
- **会话状态机 + 纯 reducer** —— 产品体验核心
- **审批裁决引擎** —— 安全边界，必须自主可控
- **工作区安全模型** —— 安全边界
- **设计系统 + Motion** —— 产品辨识度

### 哪些技术栈需要保持不变？

- Tauri 2 + Rust 宿主层
- React + TypeScript + Zustand 前端
- `@minds/runtime-contract` 共享领域类型
- Biome 格式化 + 自定义架构 lint
- OKLCH 色彩系统 + CSS token
- portable-pty 终端
- Monaco 编辑器 + xterm.js

### 哪些依赖值得替换？

**当前无迫切需要替换的依赖。** 所有核心依赖选择合理。未来如需虚拟化，可加 `@tanstack/virtual`；如需动画库统一，可评估 Motion（当前用 CSS + WAAPI，已足够）。

### 哪些功能现在不应该做？

- **Computer Use / 浏览器自动化** —— 基础执行追踪和后台任务都没做，不应跳到这个层面
- **完整 Temporal Server 引入** —— 桌面应用不需要分布式编排，用 SQLite 本地持久化足够
- **多 Runtime 并行** —— 第二个 Adapter 的前提是 Trace 和后台任务基础设施就绪
- **Capability Center 统一注册表** —— 当前分散管理（MCP/Skill/Agent 各有 UI）够用，等功能更多时再统一
- **Model Router / 多模型负载均衡** —— 当前手动切换模型够用，路由是 P4 优先级

### 接下来最有价值的 3 个开发任务是什么？

1. **Agent Trace 基础设施（P1）** —— 定义 Run/Span/Event 数据模型，接入 OMP 事件流，本地 SQLite 持久化，基础时间线 UI。这是所有后续功能（后台任务、成本分析、调试）的前提。参考 OpenTelemetry GenAI 语义约定。

2. **消息列表虚拟化（性能）** —— 用 `@tanstack/virtual` 或类似方案实现 conversation-view 的虚拟滚动。解决长对话性能问题，为后续功能（Trace 时间线、大量工具调用渲染）打好渲染基础。

3. **响应式布局落地（设计-代码差距）** —— 实现设计文档定义的 4 个断点（1440/1200/960/600），确保小窗口和不同 DPI 下的可用性。这是发布前必须解决的产品质量问题。

---

## 统计摘要

| 维度 | 数据 |
|---|---|
| Rust 源文件 | 62 `.rs` |
| Rust 测试 | ~536 函数 |
| TypeScript 源文件 | 214（app）+ 38（packages）|
| TypeScript 测试 | 51 文件 |
| Tauri IPC 命令 | 68 |
| Bridge 封装模块 | 18 |
| 文档 | 65 文件 |
| ADR | 15 |
| 研究文档 | 27 |
| 参考项目克隆 | 55+ |
| CI 作业 | 4（web / rust / app / smoke）|
| 设计 token | 84 声明 |
| 第三方来源 | 5（OMP / liquid-glass / ui-moments / snap-layout / Open Design）|
