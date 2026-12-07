# ADR-0010: Liquid Glass 视觉方向（参考图优先 + 原生渲染路线）

日期：2026-12-08 · 状态：已接受
关联：[ADR-0007](0007-public-release-scope.md)（公开发布范围）、[设计总纲 §7](../design/README.md)、[Liquid Glass 设计语言](../design/liquid-glass.md)

## 决策

1. **视觉最高优先级**：用户提供的参考截图（深色玻璃用量面板 × 紫色环境光）是 MINDS
   视觉演进的基准。方向为 Apple Liquid Glass × Linear × Claude × MINDS，
   极简、克制、高级而非炫技。
2. **分层材质系统替代均匀玻璃**：Liquid Glass 只用于**导航与交互控制层**；
   内容层用 Standard（近实心压暗卡 + 高光描边）；模态用 Smoke（背景压暗）。
   每种材质 12 个集中管理的设计 Token，组件不得写死参数。
3. **渲染路线三层**：Windows 原生走 [alphamerics/liquid-glass](https://github.com/alphamerics/liquid-glass)
   （MIT，D3D11 + Windows Graphics Capture + HLSL，broker 会话单例共享捕获）；
   broker 不可用时走 Mica/Acrylic；其余平台走 CSS 降级——**降级显式标注
   `css-fallback`，不得冒充真实折射**。
4. **与 ADR-0007 的关系**：单色决策**不撤销**。参考图的强调色只出现在功能性位置
   （进度状态色、数据密度色），符合「拒绝装饰性强调色」的既有原则；新增的是
   「功能状态色」与「环境光主题（颜色系统可切换）」两个概念。

## 理由

- 纯 CSS `backdrop-filter` 无法产生真实透射、边缘折射与色散；当前窗口不透明，
  Mica 只提供色调。用不断增加模糊和透明度掩盖差距是被明确禁止的方向。
- alphamerics/liquid-glass 与本项目同栈（Tauri 2 + Rust），MIT 许可，broker 架构
  解决了窗口捕获的性能与递归问题，material.json 与我们的 Token 集中管理同构。
  自研 D3D11 方案成本远高于采用；其他开源方案未发现同栈且同等完成度的替代。
- 参考图的内容层（数据卡片）并非玻璃而是压暗实体卡——这与 Apple HIG「材质分层」
  一致，也保证信息密集区的可读性。

## 后果

- 发布清单新增：`glass-broker.exe` 随包发布、Windows 10 1903+ 兼容性说明、
  DPI（`--force-device-scale-factor=1`）与多显示器验证项（并入 R7 验收）。
- `tauri.conf.json` 需开启 `transparent` + `decorations: false`（仅 glass 窗口）。
- 现有 glass.css 的三档玻璃降级为 css-fallback 档，保留可访问性规则
  （reduced-transparency / reduced-motion 继续全量生效）。
- 组件库落地必须复用统一组件与 Token；禁止页面级重复设计。

## 备选与否定原因

- **纯 CSS 加强版**（更厚 blur + 渐变遮罩）：被否——无法产生真透射，且方向上
  是「用假效果冒充」，正是用户禁止的做法。
- **自研 D3D11 捕获管线**：被否——成本高数周，alphamerics 已解决 broker 共享、
  自捕获排除、DPI 对齐等难点，MIT 无独占风险。
- **继续 Mica 全屏**：被否——Mica 是壁纸 tint，不是玻璃，与参考图差距本质。
