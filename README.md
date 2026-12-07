# Minds

> **One Workspace. Many Minds.**

Minds 是一个 AI Agent 桌面工作台。它以 [Oh My Pi](https://github.com/can1357/oh-my-pi)（OMP）为底层 Runtime，支持自定义 Harness、Agent、模型、MCP、Skills、工具与自动化工作流。

Minds **不是**一个聊天客户端，也不是给 OMP 套一层 GUI。

## 现状

**准备阶段（Phase 0）已完成**：研究结论、架构设计、迁移计划已入库，Tauri 2 应用骨架与设计系统基础已搭建并通过质量门禁。

下一步是 [迁移计划](docs/process/migration-plan.md) 的 Phase 1 —— 打通 Runtime 脊柱。**迁移计划待确认后执行。**

## 核心理念

| 原则             | 含义                                                                       |
| ---------------- | -------------------------------------------------------------------------- |
| OMP 是真正的核心 | 不重新实现 Runtime；只通过官方 RPC / CLI 接口驱动，不解析终端输出          |
| Runtime Adapter  | OMP、自定义 Harness、第三方 Runtime 共享同一套桌面 UI、模型配置与工作区    |
| 渐进式演进       | 以 omp GUI 为代码基线、OMP Studio 为设计参考，不推倒重写                   |
| 设计品质         | Premium · Minimal · Refined · Native · Fluid · Elegant · Spatial · Precise |

## 技术栈

Tauri 2 · Rust · TypeScript · React · Vite · Bun · Tailwind CSS · shadcn/ui · Motion · Zustand

## 文档

从 [`docs/`](docs/README.md) 开始。最值得先读的三篇：

- [三项目对照：功能、复用与迁移成本](docs/research/04-comparison-and-reuse.md)
- [架构总览](docs/architecture/README.md)
- [迁移计划](docs/process/migration-plan.md)

## 目录结构

```
apps/desktop/     Tauri 2 桌面应用（src/ 渲染层，src-tauri/ 系统壳）
crates/           不依赖 tauri 的 Rust 领域 crate
packages/         可复用 TypeScript 包（源码直出）
docs/             research 研究结论 · architecture 架构 · design 设计 · process 过程记录
scripts/          仓库脚本
```

完整的目录分类规范见 [架构总览](docs/architecture/README.md#3-目录分类规范)。

## 开发

前置：Bun ≥ 1.4.4、Rust stable（含 rustfmt 与 clippy）、Tauri 2 的[平台依赖](https://v2.tauri.app/start/prerequisites/)。

```sh
bun install                 # 安装依赖
bun run dev                 # 启动开发模式（Vite + Tauri）
bun run dev:web             # 只跑浏览器预览（无需 Rust / Tauri，见下）
bun run check               # typecheck + lint + 前端测试 + 设计门禁
bun run check:rust          # cargo fmt --check + clippy
bun run test:rust           # Rust 单测
bun run check:all           # 以上全部
```

> 运行真实的 Agent 需要系统里安装 OMP Runtime：`irm https://omp.sh/install.ps1 | iex`（Windows）或见 [omp.sh](https://omp.sh)。

### 浏览器预览

`bun run dev:web` 在普通浏览器里跑完整的对话界面，使用内置的**合成 Runtime** ——
不需要 OMP、不需要凭证、不需要模型。它回放的剧本与 Rust 契约测试是同一批文件
（`packages/runtime-contract/fixtures/`），所以 UI 行为在浏览器和桌面端一致。

| URL 参数               | 作用                                                                |
| ---------------------- | ------------------------------------------------------------------- |
| `?script=interactions` | 换成覆盖全部交互卡片的剧本（input / editor / ask / form / confirm） |
| `?runtime=missing`     | 让首次启动向导走"未安装 Runtime"分支，演示安装引导                  |

首次打开会进入四步设置向导；完成标记存在 `localStorage` 的 `minds.setup.completed`，
清掉它即可重新走一遍。

## 许可证

待定。仓库中若引入第三方代码，其版权声明登记于 `THIRD-PARTY-NOTICES.md`。
