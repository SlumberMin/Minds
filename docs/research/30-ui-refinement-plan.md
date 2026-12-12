# UI 精细化改良方案

**状态：** 设计方案 · 待实施  
**日期：** 2026-12-12  
**参考：** desktop-agent-ui（Ludi-Herry）、GitUser-Ov（app-craft-pro / app-craft-clear）

---

## 一、背景

两个参考项目的核心价值：

### desktop-agent-ui

桌面 Agent UI 工程规范，15 大类避坑指南：

- 视觉精致度铁律：0.5px 边框、3-4 种字号、`tabular-nums`、暗色字重下调
- 去 AI 味：纯平零阴影、单强调色、禁用中点分隔符
- 桌面工程：内外分层裁切、浮层阴影四参数、clip-audit 审计
- 交互细节：按钮 6 态、Switch/Checkbox/Radio 三分、加载态边界
- 液态玻璃分层：玻璃只给侧栏/工具栏，内容区纯平

### GitUser-Ov

液态玻璃设计 Skill，面向 AI 编码 Agent：

- app-craft-pro：空间液态光学、水滴表面张力、0.20s 零重影缩放
- app-craft-clear：visionOS Liquid Glass + Apple/Fluent 2 双玻璃分层
- web-craft-pro：滚轮电影感、DUO 模糊卷帘
- 附带 `audit.mjs` 自动体检脚本

## 二、对 Minds 的适用性分析

Minds 已有的设计基础：

- `docs/design/` 完整的设计语言文档
- `docs/design/liquid-glass.md` 液态玻璃规范
- `packages/ui/` 设计系统（token + 组件）
- `scripts/design-lint-app.mjs` 设计 lint
- `scripts/check-contrast.mjs` 对比度检查
- ui-moments 动效配方已部分接入

**差距：**

1. 缺少 0.5px 精细边框规范
2. 缺少 `tabular-nums` 全局应用
3. 暗色模式字重未下调
4. 浮层阴影参数未统一
5. 缺少 clip-audit 类自动检查
6. 液态玻璃配方可以更精细

## 三、改良清单

### 3.1 视觉精致度（P0）

| 项目           | 改动                                                                            | 文件           |
| -------------- | ------------------------------------------------------------------------------- | -------------- |
| 0.5px 精细边框 | `border-[0.5px] border-border/60` 替代 `border border-border`                   | 全局组件       |
| `tabular-nums` | 数字展示场景（token 统计、时间戳、计数）加 `font-variant-numeric: tabular-nums` | 相关组件       |
| 暗色模式字重   | `dark:font-light` 或 CSS `@media (prefers-color-scheme: dark)` 下调             | `packages/ui/` |
| 字号收敛       | 审计当前字号种类，收敛到 3-4 种                                                 | `docs/design/` |

### 3.2 去 AI 味（P0）

| 项目           | 改动                                             |
| -------------- | ------------------------------------------------ |
| 纯平零阴影     | 审计所有 `shadow-*`，非浮层场景移除              |
| 单强调色       | 确认全应用只有一个 `ring`/`accent` 色值          |
| 禁用中点分隔符 | 搜索 `·` 和 `•`，替换为空格或 `/`                |
| 剔除冗余文案   | 审计所有 `aria-label` 和 `title`，去掉解释性文字 |

### 3.3 浮层与裁切（P1）

| 项目         | 改动                                                   |
| ------------ | ------------------------------------------------------ |
| 浮层阴影统一 | 定义 `--shadow-popover` 四参数变量，全局复用           |
| 内外分层裁切 | 内层 `rounded-xl` + 外层 `shadow-lg`，不叠加在同一元素 |
| clip-audit   | 新增 `scripts/check-clip.mjs`，检测圆角+阴影同元素叠加 |

### 3.4 交互细节（P1）

| 项目        | 改动                                                         |
| ----------- | ------------------------------------------------------------ |
| 按钮 6 态   | default / hover / active / focus / disabled / loading 全覆盖 |
| 加载态边界  | <1s 不显示 loading、>10s 显示进度条                          |
| Switch 三分 | Switch / Checkbox / Radio 严格区分，不混用                   |

### 3.5 液态玻璃精细化（P2）

| 项目       | 改动                                              |
| ---------- | ------------------------------------------------- |
| 玻璃分层   | 侧栏/工具栏用玻璃，内容区纯平（已有，确认无违反） |
| 表面张力   | 按钮按下时的微缩效果（0.98 scale，0.1s）          |
| 零重影缩放 | 过渡用 `transform` 不用 `width/height`            |

## 四、实施顺序

1. **P0 视觉精致度** — 先改 token 和全局样式，影响面最大
2. **P0 去 AI 味** — 审计 + 清理，改动小但效果明显
3. **P1 浮层与裁切** — 定义阴影变量 + clip-audit 脚本
4. **P1 交互细节** — 逐组件补全状态
5. **P2 液态玻璃** — 微动效打磨

## 五、门禁增强

新增 `scripts/check-clip.mjs`：

- 检测同一元素同时有 `rounded-*` 和 `shadow-*`（应分层）
- 检测 `shadow-sm` 出现在非浮层组件
- 检测字号种类超过 4 种

纳入 `bun run check` 流程。

## 六、不做的事

- 不做真正的壁纸折射（Windows 能力边界不支持，已有记录）
- 不做 roll-over 电影感滚动（Minds 不是展示型网站）
- 不做水滴表面张力物理模拟（过度设计）
- 不降低无障碍标准（所有改动必须通过 contrast + a11y 检查）

## 七、验收标准

1. `bun run check` 全绿（含新增的 clip-audit）
2. 全应用字号 ≤ 4 种
3. 浮层阴影统一为单变量
4. 无 `shadow-*` 出现在非浮层组件
5. 暗色模式字重下调可感知
