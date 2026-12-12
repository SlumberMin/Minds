# 用户共创 Skill 设计

**状态：** 设计方案 · 待实施  
**日期：** 2026-12-12

---

## 一、目标

让用户发现自己的 Agent 也能帮 Minds 改代码、提 PR。

提供一个 Skill，当用户的 Agent 接到"帮 Minds 修个 bug"或"给 Minds 加个功能"时，知道：

1. 仓库在哪、结构是什么
2. 代码规范和架构约束
3. 怎么改、怎么测、怎么提交

## 二、Skill 内容

### 2.1 元信息

```yaml
name: minds-contribute
description: 为 Minds 项目贡献代码：定位代码、修改、测试、提交 PR
triggers:
  - "Minds"
  - "贡献代码"
  - "提 PR"
  - "修 bug"
  - "加功能"
```

### 2.2 Skill 正文

Skill 应包含以下章节：

#### 仓库信息

- GitHub 地址：`https://github.com/SlumberMin/Minds`
- 主分支：`main`
- 许可证：MIT

#### 目录结构速查

```
apps/desktop/src/          # React 前端（feature-based）
apps/desktop/src/bridge/   # Tauri IPC 封装（唯一可 import @tauri-apps/api 的地方）
apps/desktop/src-tauri/    # Rust 宿主（Tauri 命令层）
crates/                    # Rust 领域逻辑（不依赖 tauri）
packages/ui/               # 设计系统
docs/                      # 文档（research / design / process）
```

#### 架构约束（必须遵守）

1. React UI 只依赖 Minds Domain Models，不感知 OMP
2. OMP Wire Types 只出现在 `crates/runtime-omp` 和 `crates/vendor/`
3. `crates/*` 不依赖 `tauri`
4. 前端文件 400 行上限
5. TypeScript：tab 缩进、双引号、Biome 格式化
6. Rust：`unsafe_code = forbid`、clippy warn = deny
7. 不写 `any`，边界输入必须校验

#### 开发流程

```bash
# 前端
bun install
bun run dev          # 开发模式
bun run check        # typecheck + lint + 测试

# Rust
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 全部门禁
bun run check:all
```

#### 提交规范

- Conventional Commits：`feat(scope): 描述`、`fix(scope): 描述`
- 一个 commit 做一件事
- 不提交 `.env`、凭据、大二进制文件

#### PR 流程

1. Fork `SlumberMin/Minds`
2. 从 `main` 创建分支：`feat/xxx` 或 `fix/xxx`
3. 确保 `bun run check:all` 全绿
4. 提交 PR，描述改动内容和原因
5. 等待 review

#### 设计资源

- 设计语言：`docs/design/README.md`
- 架构规范：`docs/architecture/README.md`
- ADR 列表：`docs/process/adr/`
- 工作日志：`docs/process/work-log.md`

## 三、分发方式

Skill 以 Markdown 文件形式存放在仓库内：

```
skills/minds-contribute/SKILL.md
```

用户安装后，其 Agent 在检测到 Minds 相关任务时自动加载。

## 四、不做的事

- 不做自动 fork/PR 创建（用户自行操作）
- 不做 CI 集成（GitHub Actions 不在本 Skill 范围）
- 不做代码自动生成（只提供规范，不替用户写代码）

## 五、验收标准

1. Skill 文件存在于 `skills/minds-contribute/SKILL.md`
2. 内容覆盖仓库结构、架构约束、开发流程、提交规范
3. 用户的 Agent 加载 Skill 后能正确定位代码并遵守规范
