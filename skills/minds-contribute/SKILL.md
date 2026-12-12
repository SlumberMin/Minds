---

name: minds-contribute
description: 为 Minds 项目贡献代码——定位代码、修改、测试、提交 PR。当用户想给 Minds 修 bug、加功能、改进 UI 或提交 PR 时使用。
---

# Minds 贡献指南

你在帮用户给 Minds 项目贡献代码。Minds 是 Tauri 2 + Rust + React + TypeScript 的 AI Agent 桌面工作台，底层 Runtime 是 Oh My Pi（OMP）。

## 仓库信息

- GitHub：`https://github.com/SlumberMin/Minds`
- 主分支：`main`
- 许可证：MIT

## 目录结构

```
apps/desktop/src/            # React 前端，按功能域分目录
  features/<域>/             #   ui/ 组件、model/ 状态与纯函数、api/
  bridge/                    #   Tauri IPC 封装（唯一可 import @tauri-apps/api 的地方）
  app/、components/          #   应用装配与布局
apps/desktop/src-tauri/      # Rust 宿主
  commands/<域>.rs           #   Tauri 命令（薄适配，不写业务逻辑）
crates/<name>/               # Rust 领域逻辑（不依赖 tauri）
crates/vendor/               # 第三方原样副本（不改一行）
packages/ui/                 # 设计系统
packages/runtime-contract/   # Runtime 无关的领域类型
docs/                        # 文档
  research/                  #   外部项目研究结论、设计方案
  design/                    #   设计语言与 token
  architecture/              #   架构规范
  process/                   #   迁移计划、ADR、工作日志
```

## 架构约束（必须遵守）

1. **依赖方向**：`apps/desktop/src` → `packages/*`；`src-tauri` → `crates/*`；`crates/*` 不依赖 `tauri`
2. **前端只有 `bridge/` 能 import `@tauri-apps/api`**
3. **OMP 隔离**：OMP 的 wire 类型只能出现在 `crates/runtime-omp` 与 `crates/vendor/`。组件或 store 里出现 `extension_ui_request`、`prompt_result` 之类就是违规
4. **不写 `any`**：来自 IPC、文件、网络的输入在边界处必须校验
5. **前端文件 400 行上限**：超了就把独立逻辑抽到兄弟模块
6. **不修改 OMP**：用官方接口，不 patch，不维护 fork
7. **不解析终端输出**：Agent 状态只来自结构化 RPC 帧

## 代码风格

- TypeScript：tab 缩进、双引号、行宽 100，Biome 格式化；`strict` + `noUncheckedIndexedAccess`
- Rust：rustfmt 默认风格；`unsafe_code = forbid`；clippy 警告视为错误
- 命名：文件名按用途后缀——`*.store.ts`（Zustand store）、`*.tsx`（组件）、`*.test.ts`（测试）、`*.css`
- 一个组件只做一件事

## 开发流程

```bash
bun install
bun run dev            # 开发模式
bun run check          # typecheck + lint + 前端测试
bun run check:rust     # cargo fmt --check + clippy
bun run test:rust      # Rust 测试
bun run check:all      # 全部门禁，提交前必须全绿
```

改了 Rust 之后跑 `cargo clippy --workspace --all-targets -- -D warnings`。

## 提交规范

Conventional Commits：`feat(scope): 描述`、`fix(scope): 描述`、`docs(scope): 描述`。

- 一个 commit 做一件事
- 不提交 `.env`、凭据、大二进制文件
- 提交前 `bun run check:all` 必须全绿

## PR 流程

1. Fork `SlumberMin/Minds`
2. 从 `main` 建分支：`feat/xxx`、`fix/xxx`、`docs/xxx`
3. 跑通 `bun run check:all`
4. 提交 PR，描述改了什么、为什么改
5. 等 review

## 设计约束

改 UI 前先读 `docs/design/README.md`：

- 五种状态全覆盖（空、加载、错误、禁用、正常）
- 零 AI 味：不用中点分隔符堆叠、不堆解释性文案
- 无裸色值：一律用 token，交付前跑 `bun run design:lint`

## 常见任务定位

| 想改什么     | 去哪                                                                      |
| ------------ | ------------------------------------------------------------------------- |
| 对话界面     | `apps/desktop/src/features/conversation/`                                 |
| 审批卡片     | `apps/desktop/src/features/conversation/ui/interaction-*.tsx`             |
| 设置界面     | `apps/desktop/src/features/settings/`                                     |
| 工具调用     | `crates/tool-system/`、`crates/host-tools/`                               |
| 记忆系统     | `crates/memory/`、`apps/desktop/src-tauri/src/memory_approval.rs`         |
| 能力中心     | `crates/capability/`、`apps/desktop/src-tauri/src/commands/capability.rs` |
| 执行追踪     | `crates/agent-trace/`、`apps/desktop/src/features/trace/`                 |
| 模型与服务商 | `crates/runtime-omp/src/providers.rs`                                     |
| 设计 token   | `packages/ui/`                                                            |

## 不要做的事

- 不要从零重写已有逻辑，先查 `docs/research/07-mechanisms-to-adopt.md` 的复用清单
- 不要在 `.research/` 目录里跑 `cargo`（参考仓库的 rust-toolchain.toml 会触发工具链自动安装）
- 不要创建计划类、总结类的临时文档——结论进长期文档，过程进 `docs/process/work-log.md`
