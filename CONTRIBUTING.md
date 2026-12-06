# 贡献指南

## 开发环境

| 工具             | 要求                                                                                      |
| ---------------- | ----------------------------------------------------------------------------------------- |
| Bun              | ≥ 1.4.4（由 `package.json` 的 `packageManager` 与 `engines` 约束）                        |
| Rust             | stable，含 `rustfmt` 与 `clippy`（`rust-toolchain.toml` 声明，首次运行 cargo 时自动补齐） |
| Tauri 2 平台依赖 | 见 [Prerequisites](https://v2.tauri.app/start/prerequisites/)                             |

```sh
bun install
bun run dev
```

## Git hooks

仓库使用自带的 hooks（`.githooks/`），无需额外安装依赖。克隆后执行一次：

```sh
git config core.hooksPath .githooks
```

- `pre-commit`：对暂存的 TS / JSON / CSS 文件运行 Biome 自动修复并重新暂存；对暂存的 Rust 文件运行 `cargo fmt --check`。
- `commit-msg`：校验提交信息符合 Conventional Commits。

## 分支与提交

- `main` 始终可运行。功能在 `feat/<域>-<简述>` 上开发，修复用 `fix/<域>-<简述>`。
- 提交信息格式：`<类型>(<范围>): <描述>`，类型取 `feat fix perf refactor docs style test build ci chore revert`。
  - 例：`feat(runtime): add omp process supervisor`
  - 破坏性变更在类型后加 `!`。
- 一次提交只做一件事；提交信息描述"为什么"而不只是"做了什么"。

## 合并前检查

```sh
bun run check:all
```

要求：

- `bun run typecheck`、`bun run lint` 无错误；
- `bun run test`、`bun run test:rust` 全部通过；
- `cargo fmt --check` 与 clippy 无警告。

**新逻辑必须带测试；修复缺陷先写复现测试。**

## 代码约定

| 项         | 约定                                                                           |
| ---------- | ------------------------------------------------------------------------------ |
| 格式化     | TS / JSON / CSS 用 Biome；Rust 用 rustfmt。不要手工对抗格式化工具              |
| 类型       | 禁止 `any`；边界处校验未知输入；开启 `noUncheckedIndexedAccess`                |
| 文件规模   | 单文件不超过 400 行                                                            |
| 目录       | 新文件先对照 [目录分类规范](docs/architecture/README.md#3-目录分类规范) 再落位 |
| 依赖       | 版本精确锁定；引入新依赖前说明稳定性与必要性                                   |
| 第三方代码 | 保留版权声明并登记到 `THIRD-PARTY-NOTICES.md`                                  |

## 架构约束

- OMP 只经官方接口访问；不 patch OMP。
- UI 与 `packages/` 不出现任何 OMP 专有类型。
- `crates/*` 不依赖 `tauri`；`apps/desktop/src/bridge/` 是唯一接触 `@tauri-apps/api` 的目录。
- 影响全局的决策先写 ADR（`docs/process/adr/`）。

## 文档

- 研究结论 → `docs/research/`；决策 → `docs/process/adr/`；架构 → `docs/architecture/`；设计 → `docs/design/`；过程 → `docs/process/work-log.md`。
- 变更架构时同步更新对应文档。

## 目录分类速查

见 [`AGENTS.md`](AGENTS.md#目录) 与 [`docs/architecture/README.md`](docs/architecture/README.md#3-目录分类规范)。
