# 工作日志

按日期倒序记录做了什么、发现了什么、下一步做什么。这里写过程与临时状态；长期有效的结论请写进 `docs/research/`、`docs/architecture/` 或 ADR。

---

## 2026-12-07 · 方案修订：公开发布、单色视觉、Phase 1 双线

### 决定

- 项目目标定为公开发布；视觉保持单色，不引入品牌强调色；开发机暂未安装 OMP。三者记入 [ADR-0007](adr/0007-public-release-scope.md)。

### 完成

- 迁移计划：Phase 1 拆为线 A（契约 + 合成 Runtime + UI，不依赖 OMP）与线 B（真实 OMP）；新增版本锁门禁（B2）、录制器（B6）、会话索引只读版前移（B8）、首次启动向导（A9）；Phase 4 裁剪为首发只做设置 / Provider / 权限；新增 §7.1 首个公开版本发布清单（签名、托管下载、自动更新、隐私声明、诊断导出）。
- Runtime Adapter：审批分类输出带置信度的结构化结果；新增事件泵背压（§3.5）与合成适配器 / 事件剧本（§3.6）。
- 设计总纲：§4 单色决策与强调手段强度表；§7.1 单色下的液态玻璃（层数上限、折射、性能档位）；§12 布局与导航（52 px 图标轨 + 命令面板主入口、窗口断点、首页、向导、对话视图）。
- ADR-0004 修订：托管下载前移到发布清单，不做内嵌。
- 新增 [关键实现要点](../architecture/implementation-notes.md)：液态玻璃四层、事件泵、流式 Markdown、审批分类、监督器、事件剧本、会话索引、命令面板、卡死检测、checkpoint、向导状态机、托管下载。
- design lint 支持 OKLCH：新增自有包装 `scripts/design-lint-oklch.mjs`，第三方 `scripts/design-lint/` 保持原样；`bun run design:lint` 改指向包装。`minds.md` 补齐 `--glass-edge` / `--glass-shadow`。

### 发现

- 原 design-lint 对 OKLCH 字面量完全不识别：一个含裸 `oklch(0.42 0.2 300)` 的页面报 0 违规。token 体系全是 OKLCH，等于此前该门禁对自家页面是空转的。
- 一度直接修改了第三方 `design-tokens.mjs`，与 THIRD-PARTY-NOTICES"不原地修改"的规则冲突，已还原并改为包装方式。
- Tauri 2 `setEffects` 支持 Windows 11 `mica`、macOS 26 `liquidGlassRegular`，Linux 不支持；需单独授予 `core:window:allow-set-effects`。`acrylic` 在拖动窗口时有已知卡顿。
- 暗色 `--destructive` 已是 `oklch(0.65 0.2 25)`，对比度足够，无需调整。

### 下一步

- 确认迁移计划与 ADR-0007 后，从线 A 的 A1（`packages/runtime-contract`）开始。

---

## 2026-12-06 · Harness 机制调研（第二轮）

### 完成

**本机实测（只读）**

| 对象        | 位置                  | 结论                                                                                                                                                                                                                                                              |
| ----------- | --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Hermes      | `~/.hermes`           | config 分组（toolset 为启用单位、终端后端可插拔）；`state.db` 用 SQLite + FTS5 + trigram 双索引，messages 表 reasoning 与 content 分列、token_count 落库；SOUL.md 独立于人设；日志显示工具依赖懒安装与导入降级                                                    |
| WorkBuddy   | `~/.workbuddy`        | 17 类状态目录；SOUL/IDENTITY/USER/MEMORY 四层人设（带 `read_when`）；`sandbox.orderedRules` 逐路径 read/write/delete 三态（preset 与自定义分离）；插件 marketplace + manifest；SKILL.md 触发词 + 不适用场景 + 双语；`plans/*.md` 可审计计划；`file-history/` 快照 |
| Claude Code | `~/.claude`           | 会话 JSONL 按关注点分记录（`cost-state` / `api-request-shape` / `file-history-snapshot` / `permission-mode`）；`parentUuid` 树形；命令级 `allowed-tools`（精确到子命令与路径）；hook 带 `statusMessage` 与 `timeout`                                              |
| Codex CLI   | `~/.codex`            | **`app-server` 是完整 GUI 协议**：可导出 JSON Schema（v2 有 293 个类型、100 个方法、86 个通知）、JSON-RPC 2.0、审批携带 read/write 路径清单；`Thread*` 覆盖 list/fork/revert/compact                                                                              |
| ZCode       | `Program Files/ZCode` | 插件规范兼容 `.claude-plugin` 与 `${CLAUDE_PLUGIN_ROOT}`；`node_repl` 共享 JS 宿主；`validate-plugin.mjs` 三道安全线；design 插件 74 骨架 + 23 设计系统 + design-lint                                                                                             |

**公开源**

| 对象             | 结论                                                                                                                                                                |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Qwen Code        | daemon + SSE 多端同会话；Agent Arena（worktree 隔离多模型对比）；Goals 带独立 verifier；审批五档谱系；`/learn` `/curator` 技能自生产；daemon 默认无鉴权（反面教训） |
| Kimi Code        | Python；`Ctrl-X` shell 模式切换；`kimi acp`；`kimi migrate` 非破坏迁移；MCP 三传输 + 按会话挂载                                                                     |
| DeepSeek Harness | 一切皆插件（Cordis）；持久会话事件与 surface 事件；提示词分区；子代理可以是另一个 harness                                                                           |

**用户插件底稿吸收**

- `dsh-workflow-boost` 1.3.2 的 15 个模块与六条设计红线（只追加、最旧处替换、阈值触发、fail-open、不重复原生、静态段）整理为 [dsh-workflow-boost.md](../research/06-harness-mechanics/dsh-workflow-boost.md)。
- 底稿中的 CLI 型 / 框架型 / 提示词工程三份调研，结论并入 [07-mechanisms-to-adopt.md](../research/07-mechanisms-to-adopt.md)。

**从 ZCode design 插件吸收（已落地）**

- `docs/design/craft/`：9 份工艺规则（anti-ai-slop 七宗罪、五种必做状态、动效纪律、无障碍基线等），Apache-2.0，来源已登记。
- `scripts/design-lint/`：token 校验工具（零依赖、只读、输出行号），已成功跑通。
- `docs/design/design-system/minds.md`：token 平铺清单，作为 lint 基准。
- 设计文档新增 §2.1 "验收标准（硬性）"：五种状态全覆盖、零 AI 味、无裸色值。

**发现**

| 发现                                                                                                        | 处置                                                                                    |
| ----------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| **Codex 的 app-server 可直接导出 JSON Schema**（v2：293 类型 / 100 方法 / 86 通知），审批携带结构化路径清单 | 这是"GUI 驱动 Agent"的官方范式；写入 `06/codex.md`，并把"结构化审批"提为 07 的 E6（P0） |
| Codex `Thread*` 有 list / fork / revert / compact，而 OMP 缺 list 与 revert                                 | 写入 07 的 E8：领域能力位按 Codex 定义对齐，OMP 缺的部分由索引层补                      |
| Claude 会话用 `api-request-shape` 哈希记录请求结构                                                          | 缓存归因的底层依据，补强 07 的 D3                                                       |
| ZCode 插件规范同时支持 `.claude-plugin/` 与 `${CLAUDE_PLUGIN_ROOT}`                                         | 跨产品插件格式已趋同；Minds 不发明新格式（07 的 F1）                                    |
| ZCode 与 Codex 都有 `node_repl` 同名组件                                                                    | "共享 JS 执行宿主"是跨产品标准件，纳入 07 的 F2                                         |
| ZCode 的 `design-lint` 不解析 `oklch()`                                                                     | 在 `design-system/minds.md` 中注明；后续可补 OKLCH 解析或把 token 展开为 hex            |
| Qwen daemon 默认无鉴权                                                                                      | 记为反面案例；Minds 若开本地端口必须带 token（已进 07 的 C8）                           |
| Hermes 的 `sessions.db` / `memories.db` 为 0 字节，实际数据在 `state.db`                                    | 文档按实际表结构写                                                                      |

### 第二轮深挖（三份本机报告的修正）

独立分析对三个产品做了逐项核实，推翻了第一轮的若干数字与若干"想当然"：

| 修正项                     | 第一轮                         | 核实后                                                                                                                      |
| -------------------------- | ------------------------------ | --------------------------------------------------------------------------------------------------------------------------- |
| Codex 协议规模             | 293 v2 / 100 方法 / 86 通知    | **分两套**：带 `--experimental` 为 442 / 189 / 82（TS 981 个），不带为 293 / 110 / 87（TS 806 个）                          |
| Claude `file-history` 命名 | 未解出                         | `sha256(绝对路径)[..16] + "@vN"`，三组样本验证；回滚菜单是"代码 / 对话 / 两者"三选一                                        |
| Claude 子代理并发          | 未知                           | `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` 默认 20，嵌套深度 3                                                                  |
| Claude hook 事件           | 只见到 2 个（Pre/PostToolUse） | 全集 33 个，且 **exit 2 的含义逐事件不同**                                                                                  |
| Claude 压缩                | 未观察                         | 插入 `compact_boundary` 节点（含 pre/postTokens），旧行不删                                                                 |
| Codex TurnContext          | 按文档名 `TurnContextItem`     | 二进制无该字面量，落盘名为 `turn_context`（15 个字段）                                                                      |
| ZCode Skill frontmatter    | 认为字段较多                   | **只认 5 个键**（name/description/when_to_use/license/metadata），多余键会失去自动加载资格；description > 1024 字符直接丢弃 |
| ZCode `node_repl`          | 共享宿主                       | 还需区分：核心 `js` **持久**、`node_repl` 的 `js` **每次新 kernel**                                                         |

> 教训：`--experimental` 这类开关会让"同一命令"产出不同规模，报告必须写清前提；插件规范与实现也会脱节（ZCode 的 `ui.surfaces` 就是例子）。

### 下一步

1. ~~等三份本机深挖报告~~ → 已完成并合并。
2. 把 07 的建议映射进 [迁移计划](migration-plan.md) 各阶段任务（已映射 P0/P1 部分）。
3. 继续 Phase 1（Runtime 脊柱）。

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

| 检查                           | 结果                       |
| ------------------------------ | -------------------------- |
| `bun run typecheck`            | 2 个 workspace 均 code 0   |
| `bun run lint`                 | 56 个文件，0 问题          |
| `bun run test`                 | 2 个文件 / 6 个测试通过    |
| `bun run build`                | Vite 构建成功（JS 232 kB） |
| `cargo test -p minds-runtime`  | 8 个测试通过               |
| `cargo clippy`                 | `-D warnings` 通过         |
| `cargo check -p minds-desktop` | 通过                       |

### 发现与处置

| 发现                                                                         | 处置                                                                                                                                                  |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| 在 `.research/oh-my-pi` 内运行 `cargo` 触发了 rustup 自动安装 nightly 工具链 | 已 `rustup toolchain uninstall` 恢复原状；规则写入 `AGENTS.md`：不在 `.research/` 内跑 cargo / rustup                                                 |
| 本机未安装 `omp`，无 `~/.omp`                                                | Phase 1 前置条件；已写入迁移计划                                                                                                                      |
| 全局 git 未配置 user.name / email                                            | 仓库级配置为 `RiverSlumber <61401128+SlumberMin@users.noreply.github.com>`（取自 `gh api user`）                                                      |
| Biome 2.6 会格式化 Markdown                                                  | 确认仅表格对齐，内容无损；保留（利于统一）                                                                                                            |
| Tailwind v4 的 `@theme` 需 Biome `css.parser.tailwindDirectives`             | 已在 `biome.json` 开启                                                                                                                                |
| `dark:` 变体默认跟随系统，不跟随 `.dark` 类                                  | 已在 `theme.css` 加 `@custom-variant dark (&:is(.dark *))`，并写入设计文档                                                                            |
| shadcn 4 已从 Radix 迁到 **Base UI**，风格名 `base-nova`                     | 依赖加入 `@base-ui/react`、`class-variance-authority`、`tw-animate-css`；`components.json` 指向 `packages/ui`；token 补齐 `--sidebar-*` / `--chart-*` |
| Tauri 2.13 的 `#[tauri::command]` 在 crate 根会宏名冲突                      | 命令移入 `src-tauri/src/commands/<域>.rs` 子模块 —— 同时更符合"薄壳"分层                                                                              |
| Windows 下 `tauri-build` 强制要求 `icon.ico`                                 | `gen-icon.mjs` 增加 ICO（内嵌 PNG）生成                                                                                                               |
| storage 前缀 `minds.theme` 的 persist 结构需与 `index.html` 引导脚本一致     | 两处均按 `{ state: { mode } }` 解析                                                                                                                   |

### 下一步

1. **等待迁移计划确认**（`docs/process/migration-plan.md`，ADR-0003 / 0004 / 0005 为提议状态）。
2. Phase 1 前置：安装 OMP Runtime、配置一个 Provider、锁定目标 OMP 版本。
3. Phase 1 首批任务：vendoring `omp-rpc` → `packages/runtime-contract` → `crates/runtime-omp` → 监督器 → 最小对话视图。
