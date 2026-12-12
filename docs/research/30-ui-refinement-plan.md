# UI 精细化改良方案

**状态：** 已实施（见 §八 实施记录）  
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
2. 每个组件文件字号 ≤ 4 种；CSS 字号一律取自刻度（见 §八）
3. 浮层阴影统一为单变量
4. 无 `shadow-*` 出现在非浮层组件
5. 暗色模式字重下调可感知

## 八、实施记录（2026-12-12）

状态改为已实施。实际落地与原方案的差异：

- **边框 hairline**：不逐处写 `border-[0.5px]`，而是在 `theme.css` 的 `@theme` 里设 `--default-border-width: 0.5px`，裸 `border`/`divide-*` 全部受益；100% 缩放下仍渲染 1px，150% 以上为一个设备像素。
- **浮层阴影**：`--shadow-popover` 定义在 `@theme`（而非 `:root`），因此天然不进入 token 漂移门禁；值取接触层 + 环境层两层，均引用既有 `--glass-shadow`，不引入新颜色。已替换四处硬编码浮层阴影（瀑布图工具提示、设置对话框、命令面板、上文面板浮层），并清掉所有无内容的 `shadow-sm/md/lg` 与 `glass-modal` 上的无效 `shadow-lg`（玻璃材质层为无层 CSS，本就压过工具类层，此前为死代码）。
- **字号**：判据改为「每个组件文件至多四种字号」而非全应用四种——全应用共用八级刻度，前提不成立。Markdown 代码块由 11px 收敛到 12px（与表格同级），工具区空状态标题由 13px 收敛到 15px；同时把三张手写样式表里的裸 px 字号全部改走刻度 token（`var(--text-*)`）。
- **中点分隔符**：四十处 `·` 全部清除，按语境改为中文逗号、空格或斜杠；装饰性的 `·` 跨度直接删除（相邻布局已有 gap）。`capability-label` 与 `git-panel` 的对应单测同步更新。
- **暗色字重**：在 `.dark` 里下调 `--font-weight-normal/medium/semibold/bold/extrabold` 五档（400/500/600/700/800 → 350/450/550/650/750），工具类一次生效；`--font-weight-black` 无使用者，不列。
- **门禁**：新增 `scripts/check-clip.mjs` 并接入 `bun run check`，含五条规则（非浮层阴影、圆角与阴影同元素、单文件字号超限、CSS 裸 px 字号、非材质样式表的硬编码大阴影），材质与动效样式表（玻璃三层、控件语言）列为允许定义阴影的文件。脚本对合成违规样本验证过能检出。
- **审计结论（未改）**：强调色全应用只有 `--ring`/`--tint` 一个值，无第二强调色；Button 六态齐全；Switch/Checkbox/Radio 无混用；冗余 `title`/`aria-label` 审计未发现解释性填充文案（现有 title 均为截断展开、快捷键或语义说明）。
- **未做**：加载态的「<1s 不显示、>10s 显示进度条」未实现——现行做法是骨架屏与行内状态文案，没有会闪一下的子秒级全屏加载；若后续出现此类场景再按需补延迟容器。

规则已同步写入 `docs/design/README.md` §5 与 §6。
