# 工作日志

按日期倒序记录做了什么、发现了什么、下一步做什么。这里写过程与临时状态；长期有效的结论请写进 `docs/research/`、`docs/architecture/` 或 ADR。

---

## 2026-12-06 · Phase 0 奠基

### 完成

**研究与核实**

- 克隆并分析三个参考项目（shallow clone，均可离线查看）：
  - OMP `can1357/oh-my-pi` @ `ade4d525`，v19.4.6，MIT
  - OMP Studio `the-snowpear/omp-studio` @ `1198e2d`，v0.2.14，MIT
  - omp GUI `nornzach/oh-my-pi-gui` @ `3775e09`，v1.4.0，MIT
- 关键结论由主会话直接读源码/官方文档核实，落盘为 `docs/research/01`–`05`。核心事实：
  - OMP 的 RPC 是面向程序化宿主设计的正式协议；`sdk/rust` 有官方 Rust 客户端（`0.1.0`，`publish=false`，仅依赖 serde）。
  - RPC 共 107 种帧类型，**没有会话列表命令**；两个参考项目都直接扫描 `~/.omp/agent/sessions/*.jsonl`。（风险 R1）
  - 工具审批在 RPC 下是 `select` 帧，标题 `Allow tool: <name>`，官方文档明文记载，非解析终端输出，但是文本契约。（风险 R2）
  - OMP Studio 用 overlay + 4 个 seam 补丁改 Runtime，`docs/migrations/` 有 18 份升级报告 —— 补丁路线的维护成本实证。
  - 配置管理有官方 CLI：`omp config list --scope global --json` / `set` / `reset` / `path`。

**文档（全部入库）**

- `docs/README.md` 文档索引；`docs/research/` 5 篇；`docs/architecture/` 2 篇；`docs/design/README.md` 设计语言总纲；`docs/process/migration-plan.md`；ADR 0001–0006；`README.md`、`AGENTS.md`、`CONTRIBUTING.md`、`THIRD-PARTY-NOTICES.md`。

**工程骨架**

- Git 仓库（`main`），仓库级身份、`core.hooksPath=.githooks`、`core.autocrlf=false`。
- 规范：`.gitignore`、`.gitattributes`（LF 归一）、`.editorconfig`、`biome.json`、`tsconfig.base.json`、`vitest.config.ts`、`rust-toolchain.toml`、`Cargo.toml` workspace。
- Git hooks：`commit-msg` 强制 Conventional Commits；`pre-commit` 对暂存文件跑 Biome 与 `cargo fmt --check`。
- CI：`.github/workflows/ci.yml`（TS 全门禁 + Rust 三平台 fmt/clippy/test，排除需要平台库的 Tauri 壳）。
- `packages/ui`：设计 token（Light/Dark，OKLCH），`@theme inline` 映射，玻璃材质三级 + `@supports` / `prefers-reduced-transparency` 降级，主题 store（light/dark/system）+ 同步 hook + FOUC 预防脚本。
- `crates/runtime`：OMP 可执行文件发现（override / PATH / 已知安装位置），`--version` 容错解析，8 个单测。
- `apps/desktop`：Tauri 2 壳（`detect_runtime` 命令）+ React 外壳（导航栏、主页、Runtime 状态卡、主题切换）。
- `scripts/gen-icon.mjs`：零依赖生成 `icon.png` 与 `icon.ico`。

**验证结果（全部通过）**

| 检查                  | 结果                            |
| --------------------- | ------------------------------- |
| `bun run typecheck`   | 2 个 workspace 均 code 0        |
| `bun run lint`        | 56 个文件，0 问题               |
| `bun run test`        | 2 个文件 / 6 个测试通过         |
| `bun run build`       | Vite 构建成功（JS 232 kB）      |
| `cargo test -p minds-runtime` | 8 个测试通过            |
| `cargo clippy`        | `-D warnings` 通过              |
| `cargo check -p minds-desktop` | 通过                   |

### 发现与处置

| 发现 | 处置 |
| --- | --- |
| 在 `.research/oh-my-pi` 内运行 `cargo` 触发了 rustup 自动安装 nightly 工具链 | 已 `rustup toolchain uninstall` 恢复原状；规则写入 `AGENTS.md`：不在 `.research/` 内跑 cargo / rustup |
| 本机未安装 `omp`，无 `~/.omp` | Phase 1 前置条件；已写入迁移计划 |
| 全局 git 未配置 user.name / email | 仓库级配置为 `RiverSlumber <61401128+SlumberMin@users.noreply.github.com>`（取自 `gh api user`） |
| Biome 2.6 会格式化 Markdown | 确认仅表格对齐，内容无损；保留（利于统一） |
| Tailwind v4 的 `@theme` 需 Biome `css.parser.tailwindDirectives` | 已在 `biome.json` 开启 |
| `dark:` 变体默认跟随系统，不跟随 `.dark` 类 | 已在 `theme.css` 加 `@custom-variant dark (&:is(.dark *))`，并写入设计文档 |
| shadcn 4 已从 Radix 迁到 **Base UI**，风格名 `base-nova` | 依赖加入 `@base-ui/react`、`class-variance-authority`、`tw-animate-css`；`components.json` 指向 `packages/ui`；token 补齐 `--sidebar-*` / `--chart-*` |
| Tauri 2.13 的 `#[tauri::command]` 在 crate 根会宏名冲突 | 命令移入 `src-tauri/src/commands/<域>.rs` 子模块 —— 同时更符合"薄壳"分层 |
| Windows 下 `tauri-build` 强制要求 `icon.ico` | `gen-icon.mjs` 增加 ICO（内嵌 PNG）生成 |
| storage 前缀 `minds.theme` 的 persist 结构需与 `index.html` 引导脚本一致 | 两处均按 `{ state: { mode } }` 解析 |

### 下一步

1. **等待迁移计划确认**（`docs/process/migration-plan.md`，ADR-0003 / 0004 / 0005 为提议状态）。
2. Phase 1 前置：安装 OMP Runtime、配置一个 Provider、锁定目标 OMP 版本。
3. Phase 1 首批任务：vendoring `omp-rpc` → `packages/runtime-contract` → `crates/runtime-omp` → 监督器 → 最小对话视图。
