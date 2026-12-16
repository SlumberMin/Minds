# AGENTS.md

给在本仓库工作的 AI 助手的操作手册。先读这一篇；需要细节时再去 `docs/`。

## 用户要安装 Minds 时

如果用户发来仓库链接并明确要求安装，先读 [Agent 安装说明](scripts/install/README.md)。识别目标桌面平台，用对应脚本校验和安装最新稳定版，报告版本、SHA-256、位置和启动方式。安装桌面应用无需执行下方开发命令。不要覆盖未知安装、替用户登录或放行权限。仅分享链接时，先确认用户的意图。

## 项目是什么

Minds 是以 Oh My Pi（OMP）为底层 Runtime 的 AI Agent 桌面工作台（Tauri 2 + Rust + React + TypeScript）。它不是聊天客户端，而是支持多 Harness / Agent / 模型 / MCP / Skills / 工具 / 工作流的统一工作环境。

## 不可违反的规则

1. **OMP 只走官方接口。** 用 `omp --mode rpc-ui` 与 `omp` CLI 子命令。不修改、不 patch OMP，不维护 fork。
2. **不解析终端输出。** Agent 状态只能来自结构化的 RPC 帧或 `--mode json`。
3. **UI 与 `packages/` 对 OMP 零感知。** OMP 的 wire 类型只能出现在 `crates/runtime-omp` 与 `crates/vendor/`。组件或 store 里出现 `extension_ui_request`、`prompt_result` 之类的名字即为违规。
4. **不破坏用户的 OMP。** 不直接改写 `~/.omp` 下的文件语义；设置走 `omp config`；必须写文件时合并写入并保留未知字段；不替用户放行工具，也不偷偷收紧权限。
5. **依赖方向。** `apps/desktop/src` → `packages/*`；`src-tauri` → `crates/*`；`crates/*` 不依赖 `tauri`；应用内只有 `apps/desktop/src/bridge/` 可以 import `@tauri-apps/api`。
6. **不写 `any`。** 来自 IPC、文件、网络的输入在边界处必须校验。
7. **复用第三方代码要登记。** 保留原版权声明，写入 `THIRD-PARTY-NOTICES.md`。
8. **不要从零重写已有的成熟逻辑。** 先查 `docs/research/04-comparison-and-reuse.md` §5 的复用清单，再看 `docs/research/07-mechanisms-to-adopt.md` 有没有现成机制可吸收。
9. **设计验收有三条硬标准**：五种状态全覆盖、零 AI 味、无裸色值。见 `docs/design/README.md` §2.1；交付 HTML 前跑 `bun run design:lint`。

## 目录

| 放什么                      | 放哪                                                                             |
| --------------------------- | -------------------------------------------------------------------------------- |
| 渲染层功能域                | `apps/desktop/src/features/<域>/`（自含 `ui/` `model/` `api/`）                  |
| 应用装配、布局              | `apps/desktop/src/app/`、`components/`                                           |
| Tauri IPC 封装              | `apps/desktop/src/bridge/`                                                       |
| 设计系统                    | `packages/ui/`                                                                   |
| Rust 领域逻辑               | `crates/<name>/`                                                                 |
| 第三方 Rust 原样副本        | `crates/vendor/`（不改一行）                                                     |
| 外部项目研究结论            | `docs/research/`                                                                 |
| 各家 harness 机制与吸收清单 | `docs/research/06-harness-mechanics/`、`docs/research/07-mechanisms-to-adopt.md` |
| 架构设计                    | `docs/architecture/`                                                             |
| 设计语言                    | `docs/design/`                                                                   |
| 迁移计划、ADR、工作日志     | `docs/process/`                                                                  |

规范全文：[`docs/architecture/README.md`](docs/architecture/README.md) §3。

## 常用命令

```sh
bun install
bun run dev          # 开发模式
bun run check        # typecheck + lint + 前端测试
bun run check:rust   # cargo fmt --check + clippy
bun run test:rust
bun run check:all    # 全部门禁
```

提交前 `bun run check:all` 必须全绿。

## 代码风格

- TypeScript：tab 缩进、双引号、行宽 100，由 Biome 统一格式化；`strict` + `noUncheckedIndexedAccess`。
- Rust：rustfmt 默认风格；`unsafe_code = forbid`；clippy 警告视为错误。
- 命名：文件名按用途后缀 —— `*.store.ts`（Zustand store）、`*.tsx`（组件）、`*.test.ts`（测试）、`*.css`。
- 单文件不超过 400 行；一个组件只做一件事。

## 文档放哪

| 内容                        | 位置                                     |
| --------------------------- | ---------------------------------------- |
| 研究了外部项目 / 技术的结论 | `docs/research/`，标注哪些结论已直接核实 |
| 会影响全局的技术决策        | `docs/process/adr/` 新增 ADR             |
| 架构或目录规则的变更        | 同步更新 `docs/architecture/`            |
| 设计原则与 token            | `docs/design/`                           |
| 当天做了什么、发现了什么    | `docs/process/work-log.md`               |

写文档用中文；代码、标识符、命令保持原文。不要创建计划类、总结类的临时文档 —— 结论进对应的长期文档，过程进工作日志。

## 研究环境

`.research/`（已 gitignore）存放参考项目的本地克隆。**不要在该目录内运行 `cargo` / `rustup` 命令** —— 参考仓库自带的 `rust-toolchain.toml` 会触发工具链自动安装。

## 当前进度

Phase 0–4 已落地并随 v0.1.x 发布；2026-12 完成智能基础设施六阶段（见 [`docs/research/31-...`](docs/research/31-intelligence-infrastructure-roadmap.md)）、UI 精细化（30 号）与全仓审计整改（32 号报告），0.2.1 更新对话阅读、权限提示、首次设置和后台运行，见 [ADR-0032](docs/process/adr/0032-live-permissions-and-tray.md)。0.2.2 支持原对话重连、并行会话和能力批量安装验证，见 [ADR-0033](docs/process/adr/0033-session-reconnect.md) 和 [ADR-0034](docs/process/adr/0034-parallel-sessions.md)。五阶段中可视化工作流部分落地、第二 Runtime 仅合成适配器验证。2026-12-13 的 0.2.0 候选整改与验收边界见 [34 号审计第 8 节](docs/research/34-v0.2.0-release-audit.md#8-整改复核) 和 [ADR-0031](docs/process/adr/0031-session-prompt-and-evidence.md)。当前状态以 [`docs/process/work-log.md`](docs/process/work-log.md) 与代码为准； [`docs/process/migration-plan.md`](docs/process/migration-plan.md) 为原始计划。
