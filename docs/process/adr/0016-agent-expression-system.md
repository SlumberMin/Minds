# ADR-0016：Agent Expression System 的视觉边界

- 状态：已采纳
- 日期：2026-12-11
- 修订：[motion.md](../../design/motion.md) §5 排除清单；[设计总纲](../../design/README.md) §3、§4 色彩规则
- 依据：[agent-expression-research.md](../../design/agent-expression-research.md) §2

## 背景

AES 需要一个有生命感的 Agent Core 光球，涉及粒子、个性色和状态色，与「禁止粒子场 / 成功彩屑 / 蓝紫渐变 / 发光边框」的现行规则冲突。

## 决策

1. **粒子只存在于 Agent Core 画布内部**，是光球的物质：不铺页面、不越过画布边界、不使用彩色碎片。§5 的「粒子场」「成功彩屑」禁令对页面层继续有效。
2. **个性色是光球自身的单一色相**，以 token `--aes-core-*` 提供：Rational 跟随 `--tint`，Creative 用一个柔和紫色，Minimal 无色相。不做双色渐变，不染其他界面。
3. **功能状态色**：新增 `--aes-attention`（琥珀）与 `--aes-success`（绿）；错误复用 `--destructive`。只在对应表达期间出现在光球上。
4. **能量用透明度与尺寸表达**，不使用 `filter: blur`、`drop-shadow` 或 SVG 发光滤镜。
5. **不用 CSS blur 冒充玻璃**：只有宿主提供原生玻璃层的位置才叠玻璃表面。
6. **可信度分级**：success / celebrate / error / attention 只能由 Runtime 事实事件触发；Agent、扩展、用户的主动请求只允许 greeting / thinking / working / idle，强度上限 normal。
7. 第一版不引入新依赖：Canvas 2D + SVG + 已安装的 `motion`。

## 后果

- `theme.css` 新增 `--aes-*` token，两主题分别定义。
- 新包 `packages/expression`（纯 TS，对 React / Tauri / OMP 零感知）；渲染在 `apps/desktop/src/features/expression/`。
- Celebrate 第一版不自动触发。

## 备选

- 全屏粒子与彩屑庆祝：违背工作台定位，否决。
- three.js / Rive：依赖与资源成本过高，推迟。
