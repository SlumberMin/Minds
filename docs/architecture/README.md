# 架构总览

## 1. 一句话

Minds 是一个 Tauri 桌面应用：**Rust 领域 crate 负责 Runtime 的发现、监督与协议适配，React 渲染层只认识 Minds 自有的领域模型**，两者之间隔着 Runtime Adapter 抽象层。

```
┌─────────────────────────────────────────────────────────────┐
│  apps/desktop/src            React 渲染层                    │
│  features / components / stores —— 只依赖领域类型            │
│        │ 仅经 bridge/ 访问 Tauri IPC                          │
├───────┼─────────────────────────────────────────────────────┤
│       │  类型化命令 + 事件（Minds 领域类型，不含任何 OMP 符号）│
├───────▼─────────────────────────────────────────────────────┤
│  apps/desktop/src-tauri      系统壳（薄）：装配、窗口、托盘     │
├─────────────────────────────────────────────────────────────┤
│  crates/runtime              Runtime 无关核心                  │
│  crates/agent-trace          执行追踪模型与落库                   │
│  crates/tool-system          工具网关与执行（校验/权限/审计）      │
│  crates/schema-validator     参数校验（结构化问题）               │
│  crates/recovery             恢复决策引擎（指纹/上限/幂等重试）   │
│  crates/context-compiler     L5 上下文编译（模块预算/压缩/缓存）  │
│    发现 · 监督 · 事件泵 · 会话槽位 · 命令仲裁                  │
│  crates/runtime-omp          OMP 适配器（唯一懂 OMP 的地方）    │
│  crates/vendor/omp-rpc       OMP 官方 RPC 客户端（原样 vendoring）│
├─────────────────────────────────────────────────────────────┤
│  omp --mode rpc-ui           每个活动会话一个进程               │
└─────────────────────────────────────────────────────────────┘
```

## 2. 依赖方向（硬规则）

1. `apps/desktop/src` → `packages/*` → 外部库。**UI 与 packages 不知道 OMP 的存在。**
2. `apps/desktop/src-tauri` → `crates/*` → `crates/vendor`。
3. `crates/*` **不依赖 `tauri`**，保证领域逻辑可独立单测、可被别的壳复用。
4. OMP 的 wire 类型只允许出现在 `crates/runtime-omp` 与 `crates/vendor` 内；跨边界一律转换为 Minds 领域类型。
5. 应用内只有 `apps/desktop/src/bridge/` 可以 import `@tauri-apps/api`。
6. 未来接入其他 Runtime（自定义 Harness、第三方）= 新增一个 `crates/runtime-<name>` 适配器 + 在 Registry 注册，渲染层不变。

## 3. 目录分类规范

这是全仓库的权威目录表。**新文件先问"它属于哪一类"，再落位**；不属于任何既有类别的，先在本表登记再创建。

| 目录                              | 放什么                                            | 不放什么                                     |
| --------------------------------- | ------------------------------------------------- | -------------------------------------------- |
| `apps/desktop/src/app/`           | 应用装配：根组件、Provider、顶层布局              | 业务逻辑                                     |
| `apps/desktop/src/bridge/`        | Tauri IPC 桥：`invoke` 与事件订阅的薄封装         | UI、业务逻辑                                 |
| `apps/desktop/src/features/<域>/` | 一个功能域自含的 `ui/`、`model/`（store）、`api/` | 跨域共享组件                                 |
| `apps/desktop/src/components/`    | 应用级共享布局组件（标题栏、侧栏、面板框架）      | 领域组件                                     |
| `apps/desktop/src/stores/`        | 跨功能域的全局状态                                | 单域状态（留在域内）                         |
| `apps/desktop/src/lib/`           | 应用级工具函数                                    | 可下沉到 packages 的通用逻辑                 |
| `apps/desktop/src/styles/`        | 应用样式入口                                      | 设计 token（属于 `packages/ui`）             |
| `apps/desktop/src-tauri/src/`     | Tauri 命令、事件、窗口、托盘；**只做装配**        | 领域逻辑（下沉到 crates）                    |
| `crates/<name>/`                  | 不依赖 tauri 的 Rust 领域逻辑                     | 平台胶水                                     |
| `crates/vendor/`                  | 第三方 Rust 代码的原样副本，**不修改**            | 自己的代码                                   |
| `packages/<name>/src/`            | 可复用 TS 包，源码直出、无构建步骤                | 应用装配、平台胶水                           |
| `packages/ui/`                    | 设计系统：token、主题、Glass、shadcn 组件         | 业务组件                                     |
| `docs/research/`                  | 研究结论：外部项目分析、对照、债务                | 我们的决策（放 process）                     |
| `docs/architecture/`              | 架构设计：系统如何组织                            | 操作步骤（放 process）                       |
| `docs/design/`                    | 设计语言：视觉、交互、动效                        | 实现细节（放代码注释）                       |
| `docs/process/`                   | 过程记录：迁移计划、ADR、工作日志                 | 长期有效的知识（放 research / architecture） |
| `scripts/`                        | 仓库脚本：研究环境、发布、检查                    | 应用运行时代码                               |

### 规划中、尚未创建的目录

以下目录在对应阶段才创建，避免出现空壳：

| 目录                                                                          | 创建时机                          |
| ----------------------------------------------------------------------------- | --------------------------------- |
| `crates/vendor/omp-rpc/`、`crates/runtime-omp/`、`packages/runtime-contract/` | Phase 1                           |
| `packages/i18n/`（或等价方案）                                                | Phase 1，出现第一条面向用户文案时 |
| `apps/desktop/src/features/conversation/` 等                                  | Phase 1–2                         |

## 4. 进程模型

- **Minds 主进程**：Tauri 应用，持有窗口与 WebView。
- **Runtime 进程**：每个活动会话对应一个 `omp --mode rpc-ui`，由 `crates/runtime` 的监督器管理生命周期。同一会话不重复 attach（对 OMP 用 `get_session_lease`，对内用会话槽位表）。
- Runtime 进程崩溃不影响主进程；监督器负责带退避的重启与状态上报。

## 5. IPC 约定

- 前端到后端只走**类型化命令**，每个命令在 `bridge/` 中有唯一的封装函数；不提供通用的 `invoke(channel, payload)`。
- 后端到前端只走**类型化事件**，高频流式事件在 Rust 侧合批后再发。
- Tauri capability 按窗口最小授权；需要新增权限时必须同时更新本文档。

## 6. 相关文档

- [Runtime Adapter 设计](runtime-adapter.md)
- [关键实现要点](implementation-notes.md)
- [迁移计划](../process/migration-plan.md)
- [ADR 索引](../process/adr/README.md)
