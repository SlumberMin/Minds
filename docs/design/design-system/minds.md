---

name: minds
description: Minds design system — semantic tokens for the desktop workbench. Values mirror packages/ui/src/styles/theme.css.
---

# minds

Design-system file for `scripts/design-lint/design-lint.mjs`. It reads the four token tables below; keep their layout.

> 与 `packages/ui/src/styles/theme.css` 保持同步。theme.css 是运行时事实来源；本文件是给设计/审查用的平铺清单。
> 颜色以 OKLCH 定义（Light 为基准值）。第三方 `design-lint` 只识别 hex / rgb / hsl，
> 请用 `bun run design:lint`（`scripts/design-lint-oklch.mjs` 包装）检查，它会先把 OKLCH 展开为 hex，报告里的颜色值因此显示为 hex。

## Colors

| Token                          | Value                        | Use                               |
| ------------------------------ | ---------------------------- | --------------------------------- |
| `--background`                 | `oklch(0.985 0 0)`           | 应用底色                          |
| `--foreground`                 | `oklch(0.185 0 0)`           | 主文字                            |
| `--card`                       | `oklch(1 0 0)`               | 卡片表面                          |
| `--card-foreground`            | `oklch(0.185 0 0)`           | 卡片文字                          |
| `--popover`                    | `oklch(1 0 0)`               | 浮层表面                          |
| `--popover-foreground`         | `oklch(0.185 0 0)`           | 浮层文字                          |
| `--tint`                       | `oklch(0.55 0.2 258)`        | 系统强调色（ADR-0015）            |
| `--tint-foreground`            | `oklch(0.99 0 0)`            | 强调色上的文字                    |
| `--tint-soft`                  | `oklch(0.55 0.2 258 / 0.12)` | 强调色浅底（当前项、选中）        |
| `--primary`                    | `var(--tint)`                | 主操作（强调色）                  |
| `--primary-foreground`         | `var(--tint-foreground)`     | 主操作文字                        |
| `--secondary`                  | `oklch(0.955 0 0)`           | 次要表面                          |
| `--secondary-foreground`       | `oklch(0.235 0 0)`           | 次要文字                          |
| `--muted`                      | `oklch(0.955 0 0)`           | 弱化表面                          |
| `--muted-foreground`           | `oklch(0.48 0 0)`            | 弱化文字（不低于 AA）             |
| `--accent`                     | `oklch(0.94 0 0)`            | 悬停/选中表面                     |
| `--accent-foreground`          | `oklch(0.235 0 0)`           | 悬停/选中文字                     |
| `--destructive`                | `oklch(0.577 0.245 27.325)`  | 危险操作                          |
| `--destructive-foreground`     | `oklch(0.985 0 0)`           | 危险操作文字                      |
| `--aes-core-rational`          | `var(--tint)`                | Agent Core 理性个性色（ADR-0016） |
| `--aes-core-creative`          | `oklch(0.58 0.14 300)`       | Agent Core 创意个性色，仅光球内   |
| `--aes-core-minimal`           | `oklch(0.45 0 0)`            | Agent Core 极简个性色             |
| `--aes-attention`              | `oklch(0.7 0.15 70)`         | Agent 需要关注（琥珀），仅光球内  |
| `--aes-success`                | `oklch(0.6 0.14 150)`        | Agent 成功（绿），仅光球内        |
| `--aes-error`                  | `var(--destructive)`         | Agent 错误                        |
| `--border`                     | `oklch(0.9 0 0)`             | 描边                              |
| `--input`                      | `oklch(0.62 0 0)`            | 输入框描边（≥3:1）                |
| `--ring`                       | `var(--tint)`                | 焦点环                            |
| `--selection`                  | `var(--tint-soft)`           | 文本选中                          |
| `--code-bg`                    | `oklch(0.955 0 0)`           | 代码块底色                        |
| `--surface-nav`                | `oklch(0.985 0 0)`           | 玻璃-导航层（实色兜底）           |
| `--surface-float`              | `oklch(1 0 0)`               | 玻璃-浮层（实色兜底）             |
| `--surface-modal`              | `oklch(0.985 0 0)`           | 玻璃-模态（实色兜底）             |
| `--glass-edge`                 | `oklch(0% 0 0 / 0.08)`       | 玻璃边缘高光                      |
| `--glass-edge-bright`          | `oklch(100% 0 0 / 0.6)`      | 玻璃顶边高光                      |
| `--glass-edge-dark`            | `oklch(0% 0 0 / 0.07)`       | 玻璃底边阴影                      |
| `--glass-specular`             | `oklch(100% 0 0 / 0.06)`     | 玻璃顶部镜面渐变                  |
| `--glass-shadow`               | `oklch(20% 0 0 / 0.1)`       | 玻璃投影                          |
| `--sidebar`                    | `oklch(0.975 0 0)`           | 侧栏表面                          |
| `--sidebar-foreground`         | `oklch(0.185 0 0)`           | 侧栏文字                          |
| `--sidebar-primary`            | `var(--tint)`                | 侧栏主操作                        |
| `--sidebar-primary-foreground` | `var(--tint-foreground)`     | 侧栏主操作文字                    |
| `--sidebar-accent`             | `oklch(0.94 0 0)`            | 侧栏悬停/选中表面                 |
| `--sidebar-accent-foreground`  | `oklch(0.235 0 0)`           | 侧栏悬停/选中文字                 |
| `--sidebar-border`             | `oklch(0.9 0 0)`             | 侧栏描边                          |
| `--sidebar-ring`               | `var(--tint)`                | 侧栏焦点环                        |
| `--chart-1`                    | `oklch(0.32 0 0)`            | 图表序列 1（最重）                |
| `--chart-2`                    | `oklch(0.45 0 0)`            | 图表序列 2                        |
| `--chart-3`                    | `oklch(0.58 0 0)`            | 图表序列 3                        |
| `--chart-4`                    | `oklch(0.71 0 0)`            | 图表序列 4                        |
| `--chart-5`                    | `oklch(0.84 0 0)`            | 图表序列 5（最轻）                |

## Motion

Token 定义与用法见 [motion.md](../motion.md) §2；值在两套主题中一致，仅声明于 `:root`。

| Token                       | Value                               | Use                         |
| --------------------------- | ----------------------------------- | --------------------------- |
| `--motion-instant`          | `100ms`                             | 状态色变、tooltip、按压反馈 |
| `--motion-fast`             | `160ms`                             | hover/焦点过渡、图标形变    |
| `--motion-normal`           | `240ms`                             | 面板展开、popover、开关滑块 |
| `--motion-slow`             | `360ms`                             | 模态、sheet、命令面板       |
| `--motion-emergent`         | `600ms`                             | 仅限首次向导等一次性引导    |
| `--ease-standard`           | `cubic-bezier(0.2, 0, 0, 1)`        | 默认出入场                  |
| `--ease-decelerate`         | `cubic-bezier(0.25, 1, 0.5, 1)`     | 元素进入视野                |
| `--ease-accelerate`         | `cubic-bezier(0.4, 0, 1, 1)`        | 元素离开视野                |
| `--ease-spring`             | `cubic-bezier(0.34, 1.56, 0.64, 1)` | 小控件过冲（≤32px 元素）    |
| `--ease-emphasized`         | `cubic-bezier(0.3, 0, 0.3, 1.2)`    | 中等面板轻弹性              |
| `--spring-snappy`           | `500 / 30`（stiffness/damping）     | WAAPI/原生层：开关类        |
| `--spring-soft`             | `260 / 24`                          | WAAPI/原生层：面板类        |
| `--spring-bouncy`           | `400 / 18`                          | WAAPI/原生层：庆祝类        |
| `--motion-rise`             | `8px`                               | hover 抬升、菜单入场位移    |
| `--motion-enter-y`          | `16px`                              | 面板/卡片入场最大纵向位移   |
| `--motion-scale-press`      | `0.97`                              | 按压缩放                    |
| `--motion-scale-modal-from` | `0.96`                              | 模态入场起始缩放            |

## Materials

三档材质（Liquid Glass / Standard / Smoke）的职责划分见
[liquid-glass.md](../liquid-glass.md) §2；光学属性共用 `--glass-*`，此处只登记各档差异。

| Token                        | Value                   | Use                        |
| ---------------------------- | ----------------------- | -------------------------- |
| `--mat-liquid-opacity-nav`   | `82%`                   | 导航层透光度               |
| `--mat-liquid-opacity-float` | `70%`                   | 浮层透光度（更透，见内容） |
| `--mat-liquid-saturation`    | `1.5`                   | 玻璃背后饱和度提升         |
| `--mat-liquid-blur-nav`      | `18px`                  | 导航层模糊半径             |
| `--mat-liquid-blur-float`    | `28px`                  | 浮层模糊半径               |
| `--mat-smoke-opacity`        | `88%`                   | 模态层透光度               |
| `--mat-smoke-saturation`     | `1.4`                   | 模态层饱和度               |
| `--mat-smoke-blur`           | `36px`                  | 模态模糊半径               |
| `--mat-smoke-scrim`          | `oklch(20% 0 0 / 0.24)` | 模态遮罩压暗               |
| `--mat-standard-surface`     | `oklch(1 0 0)`          | 内容层表面                 |
| `--mat-standard-border`      | `oklch(0.9 0 0)`        | 内容层描边                 |
| `--mat-standard-shadow`      | `oklch(20% 0 0 / 0.06)` | 内容层投影                 |

## Fonts

| Token         | Value                                                                                         | Use      |
| ------------- | --------------------------------------------------------------------------------------------- | -------- |
| `--font-sans` | `-apple-system, "Segoe UI Variable Display", "PingFang SC", "Microsoft YaHei UI", sans-serif` | 界面正文 |
| `--font-mono` | `"JetBrains Mono", "Cascadia Code", ui-monospace, Menlo, Consolas, monospace`                 | 代码     |

## Spacing

| Token        | Value  | Use      |
| ------------ | ------ | -------- |
| `--space-1`  | `4px`  | 基础刻度 |
| `--space-2`  | `8px`  |          |
| `--space-3`  | `12px` |          |
| `--space-4`  | `16px` |          |
| `--space-5`  | `20px` |          |
| `--space-6`  | `24px` |          |
| `--space-8`  | `32px` |          |
| `--space-10` | `40px` |          |
| `--space-12` | `48px` |          |

## Radii

| Token            | Value  | Use                                                    |
| ---------------- | ------ | ------------------------------------------------------ |
| `--radius-sm`    | `4px`  | 小控件                                                 |
| `--radius-md`    | `6px`  | 按钮/输入                                              |
| `--radius-lg`    | `8px`  | 面板                                                   |
| `--radius-xl`    | `12px` | 卡片                                                   |
| `--radius-2xl`   | `14px` | 浮层                                                   |
| `--radius-3xl`   | `20px` | 大容器                                                 |
| `--radius-panel` | `24px` | 玻璃面板（L1，参考图实测 ≈24px；原生玻璃面按同值圆角） |
| `--radius-card`  | `14px` | 玻璃上的内容卡（L2，参考图实测 14–16px）               |

## Usage

- Use these tokens only. Where a token is a CSS custom property, define it in `:root` and reference it as `var(--name)`.
- Dark mode overrides live in `.dark` in `theme.css`; 不要在本文件里写 Dark 值，避免双源。
- 品牌决策（2026-12-07）：保持单色，不引入品牌强调色。强调手段见 `docs/design/README.md` §4.1；`--destructive` 是唯一常驻的有色相 token；`--aes-*` 状态与个性色只在 Agent Core 光球内、对应表达期间出现（ADR-0016）。
- **已决（2026-12-08）**：`--chart-1`…`--chart-5` 统一为灰阶梯度（Light `0.32→0.84`，Dark `0.92→0.4`，色度全为 0），序列靠明度台阶加纹理区分，不靠色相。两个 lint 脚本不再跳过它们：它们现在是已登记的 token，改回带色相会直接让门禁变红。
- **对比度（2026-12-08）**：正文与弱化文字在两套主题下都 ≥ 4.5:1；`--input`（输入框边界）在两套主题下 ≥ 3:1。`--border` / `--sidebar-border` 是分隔发丝线，默认只有 ~1.3:1 —— 控件靠文字标签与 `--ring` 识别，不靠发丝线。系统开启「更多对比度」时（`@media (prefers-contrast: more)`），发丝线统一换成 `--muted-foreground`、焦点环换成 `--foreground`、玻璃层改为不透明，仍然不引入新颜色。
