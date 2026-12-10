# MINDS Motion 设计系统

> 2026-12-08 · 目标：macOS / iOS 级细腻、自然、有物理感的交互。
> 参考研究：[guanmo/ui-moments](https://github.com/guanmo-ai/ui-moments)（MIT，144 个交互图鉴，参数可导出）、
> [uiskills.design/zh/effects](https://uiskills.design/zh/effects)（效果词典，六类 200+ 条目）。
> 本文档不是动画展示清单——是整个产品共用的微交互规范；每个动效必须有 token、有状态归属、有 reduced-motion 降级。

## 1. 原则

| #   | 原则                                | 含义                                                                                                  |
| --- | ----------------------------------- | ----------------------------------------------------------------------------------------------------- |
| 1   | **动效有目的**                      | 只服务于三件事：反馈（我按到了）、空间（它从哪来）、引导（看这里）。装饰性动效一律不做                |
| 2   | **物理感来自 spring，不是 from/to** | 交互性控件（开关、滑块、指示条）用带过冲的曲线；面板出入场用平滑减速曲线——快启动、缓停靠              |
| 3   | **位移小、时间短**                  | 入场位移 ≤ 16px、scale ≤ 4%、常规时长 ≤ 360ms。大位移大时长是网页感，不是桌面感                       |
| 4   | **只动合成层**                      | 只允许 `transform` / `opacity` / `filter` 参与动画；禁止 width/height/top/left 动画（触发布局，掉帧） |
| 5   | **token 集中，禁止写死**            | 组件里不许出现裸 `150ms`、裸 `ease`；一律用 `--motion-*`。design-lint 后续加查                        |
| 6   | **系统偏好优先**                    | `prefers-reduced-motion` 下所有动效退化为瞬时状态切换（glass.css 已有 Tier D 基线，本系统沿用）       |

## 2. Motion Tokens（theme.css `:root`，两主题共用）

### 2.1 Duration

| Token               | 值    | 用途                                  |
| ------------------- | ----- | ------------------------------------- |
| `--motion-instant`  | 100ms | 状态色变、tooltip 显隐、按下反馈      |
| `--motion-fast`     | 160ms | hover/焦点过渡、图标形变、菜单项高亮  |
| `--motion-normal`   | 240ms | 面板展开、popover、下拉菜单、开关滑块 |
| `--motion-slow`     | 360ms | 模态出入场、sheet、大型面板、命令面板 |
| `--motion-emergent` | 600ms | 仅限首次向导场景切换等一次性引导      |

### 2.2 Easing

| Token               | 值                                  | 用途                                                           |
| ------------------- | ----------------------------------- | -------------------------------------------------------------- |
| `--ease-standard`   | `cubic-bezier(0.2, 0, 0, 1)`        | 默认。出入场通用（iOS 标准减速曲线）                           |
| `--ease-decelerate` | `cubic-bezier(0.25, 1, 0.5, 1)`     | 元素进入视野（快出缓停）                                       |
| `--ease-accelerate` | `cubic-bezier(0.4, 0, 1, 1)`        | 元素离开视野（缓起快走）                                       |
| `--ease-spring`     | `cubic-bezier(0.34, 1.56, 0.64, 1)` | 小控件过冲：开关、指示条、勾选图标。**只用于 ≤ 32px 的小元素** |
| `--ease-emphasized` | `cubic-bezier(0.3, 0, 0.3, 1.2)`    | 需要轻微弹性的中等面板（命令面板入场）                         |

### 2.3 Spring 参数（CSS 无法表达真 spring；供 WAAPI / 未来原生层使用）

| Token             | mass / stiffness / damping | 手感                     |
| ----------------- | -------------------------- | ------------------------ |
| `--spring-snappy` | 1 / 500 / 30               | 快速回弹，开关类         |
| `--spring-soft`   | 1 / 260 / 24               | 轻微惯性，面板类         |
| `--spring-bouncy` | 1 / 400 / 18               | 明显弹跳，仅限庆祝类反馈 |

### 2.4 位移与缩放

| Token                  | 值       | 用途                      |
| ---------------------- | -------- | ------------------------- |
| `--motion-rise`        | 8px      | hover 抬升、菜单入场位移  |
| `--motion-enter-y`     | 16px     | 面板/卡片入场最大纵向位移 |
| `--motion-scale-press` | 0.97     | 按压缩放                  |
| `--motion-scale-modal` | 0.96 → 1 | 模态入场缩放区间          |

## 3. 微交互规范（按组件）

来源标注：摘自 uiskills 词典中**适合产品级桌面应用**的条目；炫技类见 §5 排除清单。

### 3.1 基础控件

| 组件              | 状态     | 动效                                              | 参数                                                            |
| ----------------- | -------- | ------------------------------------------------- | --------------------------------------------------------------- |
| Primary Button    | pressed  | scale + 材质加深                                  | `--motion-scale-press` / `--motion-instant` / `--ease-standard` |
| 所有 Button       | hover    | 亮度抬升 + `--motion-rise` 上浮（仅浮动层级按钮） | `--motion-fast`                                                 |
| Icon Button       | hover    | 背景圆淡入，无位移                                | `--motion-fast`                                                 |
| Toggle            | 切换     | 滑块平移，带过冲                                  | `--motion-normal` / `--ease-spring`                             |
| Segmented Control | 切换     | 指示块滑动 + 宽度过渡（Sliding Tab Indicator）    | `--motion-normal` / `--ease-spring`                             |
| Text Input        | focus    | 边缘光 ring 淡入 + 玻璃边缘高光增强               | `--motion-fast`                                                 |
| Text Input        | 校验失败 | 横向抖动一次（Error Shake）                       | 位移 ±4px × 3 / 240ms，之后静止                                 |
| Slider            | 拖拽     | 拇指 scale 1.1，松手回弹吸附                      | `--ease-spring`                                                 |
| Checkbox / Radio  | 勾选     | 对勾沿笔画描边（stroke-dashoffset）               | `--motion-fast` / `--ease-decelerate`                           |

### 3.2 容器与浮层

| 组件               | 动效                                                              | 参数                                                          |
| ------------------ | ----------------------------------------------------------------- | ------------------------------------------------------------- |
| Modal              | 背景压暗 + 面板 scale 0.96→1 + fade 入场；退场反向，更快          | `--motion-slow` 入 / `--motion-fast` 出 / `--ease-decelerate` |
| Popover / Dropdown | 从锚点方向 `--motion-rise` 位移 + fade；transform-origin 跟随锚点 | `--motion-normal` / `--ease-decelerate`                       |
| Command Palette    | 同 Modal，但用 `--ease-emphasized` 轻弹性                         | `--motion-slow`                                               |
| Sheet / 侧栏抽屉   | 沿边缘滑入，无缩放                                                | `--motion-slow` / `--ease-standard`                           |
| Tooltip            | fade + 2px 位移，延迟 300ms 后显隐                                | `--motion-instant`                                            |
| Context Menu       | 同 Popover，但无过冲（右键菜单要快）                              | `--motion-fast`                                               |

### 3.3 列表与会话

| 组件           | 动效                                                           | 参数                                    |
| -------------- | -------------------------------------------------------------- | --------------------------------------- |
| 会话列表入场   | 交错淡入（Staggered Reveal），每项延迟 +30ms，上限 8 项        | `--motion-normal` / `--ease-decelerate` |
| 列表项 hover   | 背景淡入 + 行内操作按钮显现（Hover Reveal Actions）            | `--motion-fast`                         |
| 列表边缘       | 滚动方向边缘渐隐提示还有内容（Scroll Edge Fade，已实现，保持） | —                                       |
| 流式消息       | 新内容高度增长用 opacity 补间，不做逐字位移                    | `--motion-instant`                      |
| 发送消息       | 输入行消息滑入对话流 + 纸飞机飞出动画（Paper Plane Send）      | `--motion-normal` / 飞出 560ms          |
| 加载中         | 骨架屏扫光（Skeleton Shimmer）——**不是旋转 spinner**           | 扫光周期 1.4s，匀速                     |
| 加载中（对话） | 三点呼吸球（Breath Orb），scale + opacity 交错                 | 周期 2.4s / 三球交错 300ms              |
| 卡死检测警告   | 边缘一次性呼吸光提醒，不循环                                   | 单次 800ms                              |

### 3.4 反馈

| 场景                     | 动效                                                                                              |
| ------------------------ | ------------------------------------------------------------------------------------------------- |
| 复制成功                 | 按钮图标瞬时换成对勾，1.5s 后换回（Copy Confirmation）                                            |
| 提交成功（对话回合完成） | 勾选描边动画（Animated Checkmark）                                                                |
| 发送失败                 | 消息卡轻微抖动 + 边缘短暂红光，不弹 toast                                                         |
| Git 提交成功             | 提交框收起 + 状态行淡入新摘要                                                                     |
| 长按/危险操作            | `HoldToConfirm` 组件可用（填充条 + 颤抖 + 对勾）；桌面右键确认仍优先，审批对话框入场用 Modal 规范 |
| 乐观更新                 | 点赞/启停类开关先变状态再等确认，失败回滚（Optimistic Like）——已在开关类实现                      |

## 4. 与 Liquid Glass 的配合

玻璃材质的动效归属见 [liquid-glass.md](liquid-glass.md) §材质。交界处约定：

- **Hover Glare（掠光）**：Liquid Glass 层级（导航/浮动工具栏）悬停时一道斜向高光掠过表面，对应 glass token `--glass-specular` 增强；时长 `--motion-slow`，只允许 transform 实现。
- **材质切换**：玻璃三档（liquid/standard/smoke）之间不直接动画——层级变化用面板出入场表达，材质本身瞬时切换（动画模糊半径会掉帧）。
- **边缘高光**：focus/hover 时 `--glass-edge-bright` 透明度过渡，时长 `--motion-fast`。

## 5. 排除清单（零 AI 味的动效版）

以下条目在 uiskills/ui-moments 中存在，但**禁止进入 Minds**：光标拖尾 / 粒子场 / 极光背景 / 霓虹闪烁 / 故障字效 / 打字机装饰 / 鼠标聚光 / 视差滚动装饰 / 无限跑马灯 / 液态铬字 / 悬停字符解码 / 成功彩屑。理由与 §2 原则一致：产品是工作台，动效服务于操作理解，不是演示页。

## 6. 实现纪律

1. 所有 token 定义在 `packages/ui/src/styles/theme.css` `:root`（含 dark 覆盖仅限颜色类；motion 值两主题一致）。
2. Tailwind 侧用 `motion-safe:` / `reduced-motion:` 变体 + 任意值引用 token（`duration-(--motion-fast)` 类写法以项目 Tailwind 版本为准，落地时核对）。
3. 组件库新增动效必须：token 化、登记进本文档对应表、提供 reduced-motion 降级。
4. 交错入场/描边/扫光等复合动效，实现放 `packages/ui/src/styles/motion.css`（本规范落 token 时新建），组件只挂 class。
5. 交付前跑 `bun run check:all`；design-lint 拓展裸 duration 检查（后续任务）。

## 7. 落地批次

| 批次 | 内容                                                                      | 状态                                                                                            |
| ---- | ------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| M1   | token 进 theme.css + motion.css 基础设施                                  | ✅ 2026-12-08                                                                                   |
| M2   | 基础控件组件库（Button / IconButton / Switch / TextField）+ 动效类 + 单测 | ✅ 2026-12-08（试点：Git 提交按钮、模型选择器）                                                 |
| M3   | 浮层与面板（modal/popover/palette/tooltip）                               | ✅ 2026-12-09（下拉与右键改用 `minds-popover-in`；tooltip 仍用系统 title）                      |
| M4   | 列表与反馈（交错入场/骨架屏/错误抖动/复制确认）                           | ◐ 2026-12-09 交错入场、骨架屏已用；复制确认按 ui-moments Copy Button 落地；错误抖动待真实挂载点 |
| M5   | 与 Liquid Glass 原生层联调（掠光、边缘高光），随 ADR-0010 第四阶段        | ◐ 2026-12-09 CSS 档掠光接到侧栏「新建任务」；原生层联调待真机                                   |

## 8. ui-moments 控件语言（2026-12-09 采纳，12-10 扩展）

全部基础按钮改用 ui-moments 的「pill」配方，改写到 Minds token 上：

| 细节     | 做法                                                                    |
| -------- | ----------------------------------------------------------------------- |
| 形状     | 胶囊（`rounded-full`）                                                  |
| 阴影     | 顶部亮边 + 近处 1–2px 收边 + 远处 18px 柔光；主按钮远光带强调色         |
| 悬停     | 只降不透明度到 0.91（仅精确指针设备），不位移                           |
| 按下     | spring 缩放到 0.95、不透明度 0.82，45–100ms                             |
| 标签切换 | 旧标签上滑淡出，新标签从下方 spring 升入（`.minds-swap`，复制按钮已用） |
| 开关     | 滑块两层阴影，`cubic-bezier(0.3, 1.45, 0.5, 1)` 520ms 过冲              |

减少动态效果时全部瞬时切换。

### 8.1 新增组件（2026-12-10）

从 ui-moments 吸收并改写到 Minds token 的六个组件，全部放 `packages/ui/src/components/`：

| 组件             | 来源              | 要点                                                                                              |
| ---------------- | ----------------- | ------------------------------------------------------------------------------------------------- |
| Ink Switch       | Ink Toggle        | 点击时 knob 挤压（WAAPI 520ms 四帧）+ clip-path circle 墨水扩散（640ms on / 460ms off）+ 三滴溅射 |
| Paper Plane Send | Paper Plane       | 发送按钮纸飞机飞向右上（70px, −46px）旋转淡出 560ms，1.6s 后从对面飞回 480ms                      |
| Hold to Confirm  | Hold to Confirm   | 长按 1.1s 填充条扫过；>55% 标签颤抖；完成后缩成圆 + 对勾描边，1.8s 重置                           |
| Download Ring    | Download Ring     | 胶囊→圆形折叠（450ms spring）；SVG 环 stroke-dashoffset 跟进度；完成对勾描边后 1.7s 复位          |
| Breath Orb       | Breathe           | 纯 CSS 呼吸：scale 0.82→1 + opacity 0.4→0.85，2.4s 周期，三球交错 300ms                           |
| Tide Progress    | Water Wave Circle | Canvas 圆形容积进度；弹簧（stiffness 46 / damping 10.5）驱动水位；双层波浪差速                    |

所有组件遵循 §1 原则：token 化时长与缓动、`prefers-reduced-motion` 降级、只动合成层。
