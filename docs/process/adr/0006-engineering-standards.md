# ADR-0006 工程规范基线

- **状态**：已采纳
- **日期**：2026-12-06

## 背景

两个参考项目的工程质量差异明显：OMP Studio 用最严的 TypeScript 配置但没有 lint / format 工具；omp GUI 用 Biome 但关闭了 a11y 规则。两者都有巨型文件与平铺目录。Minds 从第一天起就应避免这些债务。

## 决策

| 方面          | 规范                                                                                                                     |
| ------------- | ------------------------------------------------------------------------------------------------------------------------ |
| 语言与类型    | TypeScript 严格档：`strict`、`noUncheckedIndexedAccess`、`verbatimModuleSyntax`、`noUnusedLocals/Parameters`；禁止 `any` |
| Rust          | edition 2024；`unsafe_code = forbid`；`clippy::all` + `clippy::cargo` 为 warn，检查时 `-D warnings`                      |
| Lint / Format | TS / JSON / CSS 用 **Biome**（format + lint + import 排序），tab 缩进、双引号、行宽 100；Rust 用 rustfmt 默认风格        |
| 包管理        | **Bun** workspaces；依赖版本在 `package.json` 中**精确锁定**                                                             |
| 包的结构      | `packages/*` 源码直出，无构建步骤；应用是唯一的构建入口                                                                  |
| 测试          | 前端 **Vitest**，Rust **cargo test**，各只有一套；新逻辑必须带测试                                                       |
| 提交          | **Conventional Commits**，由 `commit-msg` hook 强制                                                                      |
| 提交前检查    | `pre-commit` hook 对暂存文件运行 Biome 与 `cargo fmt --check`                                                            |
| 分支          | `main` 受保护；功能分支 `feat/<域>-<简述>`，修复 `fix/<域>-<简述>`                                                       |
| CI            | 每次 push / PR：typecheck、lint、test、前端构建、Rust fmt / clippy / test                                                |
| 文档          | 研究结论入 `docs/research`，决策入 `docs/process/adr`，架构入 `docs/architecture`，设计入 `docs/design`                  |
| 依赖选型      | 以兼容性、稳定性、维护活跃度为据；不引入不成熟依赖；锁定版本                                                             |

## 依据

用户明确要求工程规范化；[技术债务清单](../../research/05-tech-debt-and-risks.md) A3–A8、D1–D3 均指向同一组措施。

## 后果

- 提交有统一格式，历史可自动生成变更日志；
- 工具链只有 Biome 与 rustfmt 两个 formatter，认知负担低；
- 行数门禁与边界 lint 在 Phase 1–2 接入（见迁移计划 2.9）。
