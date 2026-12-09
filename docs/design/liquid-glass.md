# MINDS Liquid Glass 设计语言

> 状态：**第一阶段（视觉研究）完成，第二阶段（Token 系统）落地，第三、四阶段（原型 + 原生真机验证）完成**（2026-12-08）。
> 视觉目标：用户提供参考图（QuotaView 用量面板，深色玻璃 × 紫色环境光）为最高优先级。
> 方向：Apple Liquid Glass × Linear × Claude × MINDS。与 [ADR-0010](../adr/0010-liquid-glass-visual-direction.md) 配套。
> 本文不改变 [README](README.md) 的既有原则（零 AI 味、无裸色值、说人话全部继续有效）——
> 它把 §7 的玻璃系统从「三档 CSS 玻璃」升级为「三层材质系统」。

## 1. 参考图视觉研究（逐项核实，非臆测）

对两张参考截图的逐像素观察结论：

### 1.1 材质层级（三层，不是一层玻璃）

| 层          | 实现                            | 观察                                                                                                                         |
| ----------- | ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| L0 桌面     | 紫色环境光壁纸（抽象光带）      | 面板后方清晰可见，是整个画面「活」的来源                                                                                     |
| L1 主面板   | **低透明度深色玻璃**            | 整体近黑（约 85–90% 不透明），但**底部边缘透射渐变增强**——壁纸紫色光带在面板下缘明显透出。透射不是均匀的，中心可读、边缘通透 |
| L2 内容卡片 | **更深的实体卡 + 1px 高光描边** | 账户卡、额度区浮在 L1 上，比面板更暗，顶部有亮内描边（specular edge），卡片上缘有一道微弱内渐变                              |

**这是与本项目当前实现最本质的差异**：当前 glass.css 是「均匀 blur + 均匀半透明」，
参考图是「边缘透射 > 中心」的梯度玻璃，且内容层根本不是玻璃——是压暗的实体卡。

### 1.2 高光系统（Specular / Inner / Edge）

- 面板与卡片**顶部 1px 亮内描边**（入光侧），底部 1px 暗描边（背光侧）——当前 glass.css 已有雏形（`--glass-edge-bright/dark`），参考图的对比度更高；
- 圆角处高光沿边缘流动（折射的表现），直线段高光更细；
- 药丸控件（tab、分段控件选 中态）整体提亮，像「实心发光玻璃」，与面板的暗玻璃形成对比。

### 1.3 颜色系统

- 基调：**单色深色**（黑→紫灰过渡，来自壁纸透射，不是 painted color）；
- 强调色**只出现在功能性位置**：进度条状态色（红=告警 / 绿=健康）、热力图数据密度（蓝）、品牌 logo。这与 ADR-0007「拒绝装饰性强调色」**一致而非冲突**——补充的是「功能状态色」与「环境光主题」两个概念；
- 文字三级：主文白（近纯白）→ 次级 60–70% → 标签 45–55%；数字永远最高对比。

### 1.4 排版与数字

- 超大粗体数字（`4%`、`136M`、`$1,345`）是视觉锚点，字号约为标签的 3–4 倍；
- 标签极小（≈11px 等效）、灰度 55%、大量 letter-spacing；
- 数字与标签永远成对出现：上标签下数字，左对齐，基线稳定。

### 1.5 圆角 / 阴影 / 间距

- 圆角三档：面板 ≈24px、卡片 ≈14–16px、药丸全圆；
- 阴影：L1 面板下方大而软的深色投影（悬浮感来自阴影+透射叠加，不靠边框）；
- 间距：卡片内边距 ≈16–20px，卡片间距 ≈12px，区块间距 ≈24px——外松内紧。

### 1.6 控件细节

- 分段控件（每天/每周/累计）：选 中=白色药丸提亮，未选中=透明纯文字；
- 悬浮圆形按钮（刷新/设置）：小玻璃圆盘，1px 高光边，hover 提亮；
- 滚动条：细（≈6px）、圆角、半透明，hover 加深；
- 热力图：方块 ≈10px、间距 4px、空档 = 极低对比灰，数据 = 蓝 gradient。

## 2. 分层 Material System（三层材质，职责固定）

> Apple HIG 原则（用户明确要求收录）：**Liquid Glass 属于导航与交互控制层；
> 内容层使用更适合阅读的标准材质。不是每个按钮都变成玻璃。**

| 材质                        | 用途                                                                    | 透明度           | 模糊       | 特征                                           |
| --------------------------- | ----------------------------------------------------------------------- | ---------------- | ---------- | ---------------------------------------------- |
| **Liquid Glass**（交互层）  | 主导航、浮动工具栏、Tab Bar、悬浮快捷操作、弹出菜单、需要突出交互的控件 | 高（真透射）     | 中         | 真折射 + 边缘高光 + 色散；hover/按压有材质变化 |
| **Standard**（内容层）      | 主内容区、数据表格、代码编辑器、日志、复杂信息卡片                      | 低（近实心）     | 无         | 压暗实体卡 + 1px 高光描边；可读性绝对优先      |
| **Smoke / Modal**（遮罩层） | 模态窗口、确认弹窗、权限审批、聚焦操作                                  | 背景 40–60% 压暗 | 背景深模糊 | 玻璃面板浮于压暗背景之上，层级最明确           |

每种材质统一 12 个 Token（集中管理，组件不得写死）：
`transparency / blur / tint / saturation / refraction / edge-highlight / inner-highlight / shadow / border / radius / noise / elevation`。

## 3. 组件设计规范（用户规则收录）

| 组件       | 设计要求                               |
| ---------- | -------------------------------------- |
| 主按钮     | 有材质、有光泽、有按压反馈，但保持清晰 |
| 次级按钮   | 更轻、更透明，避免抢主按钮视觉         |
| 图标按钮   | 光学居中、统一线宽、悬停有细微反馈     |
| 输入框     | 内嵌式玻璃，焦点状态有柔和边缘光       |
| 开关       | 精细的滑块、状态过渡和触感反馈         |
| 菜单       | 悬浮玻璃，打开时有空间连续性           |
| 弹窗       | 背景压暗，玻璃层突出，层级明确         |
| 进度条     | 精细的轨道、填充、渐变和运动           |
| Agent 卡片 | 主要内容清晰，玻璃作为环境层而非信息层 |

**十种状态全覆盖**（延续 §2.1 验收标准）：Default / Hover / Focus / Pressed / Active /
Selected / Disabled / Loading / Error / Success——不存在只有静态截图的组件。

**组件库清单**（后续逐批落地，先原型后推广）：

- 基础控件：Primary/Secondary/Icon Button、Toggle、Checkbox、Radio、Slider、Segmented Control、Text/Search Input、Dropdown、Tooltip
- 导航：Sidebar、Floating Dock、Tab Bar、Toolbar、Breadcrumb、Context Menu
- 容器：Glass Panel、Floating Panel、Card、Popover、Modal、Sheet、Command Palette
- Agent 专属：Agent Status、Model Selector、Task Progress、Token Usage、Tool Call、Approval Dialog、Agent Avatar、Execution Timeline、Task Card

**禁止**：每个页面重新设计按钮；未设计就使用的默认 HTML 控件；未经设计的第三方组件。

## 4. Motion（Motion Tokens）

参考 Apple 自然运动：按钮按下轻微缩放（0.96–0.98）+ 材质提亮；悬浮克制（亮度/边缘变化，不位移）；
弹出菜单从触发点展开（空间连续性，transform-origin 跟随）；面板展开收带有弹性（spring）；
页面切换淡入淡出+8–12px 位移，不跳变；加载状态用材质呼吸/进度弧，不用廉价旋转图标。

Token：`duration（fast 120 / base 200 / slow 320 ms）· spring（damping/stiffness 成对）· easing（标准曲线 + 入场/出场曲线）· scale · opacity · translation`。
`prefers-reduced-motion` 全量降级为瞬时状态切换（现有 Tier D 规则继续有效）。

**动画必须有明确目的**：不是所有东西都在动。一次交互只动一个属性组。

## 5. 技术路线（如实分层，不允许假效果冒充真折射）

### 5.1 当前能力与限制（核查结论，非假设）

| 能力                     | 现状                                   | 能否达到参考图                                            |
| ------------------------ | -------------------------------------- | --------------------------------------------------------- |
| CSS `backdrop-filter`    | 已有三档玻璃（glass.css 128 行）       | ❌ 只模糊**应用内部**背景；窗口不透明时模糊的是自己的底色 |
| Windows Mica             | 已接入（window-vibrancy，material.rs） | ⚠️ 只给壁纸**色调**，无折射、无高光、透射不可控           |
| Windows Acrylic          | 降级路径                               | ⚠️ 均匀模糊，无折射/色散，性能开销大                      |
| 窗口透明                 | `tauri.conf.json` 未开 `transparent`   | 需开启才能有任何真透射                                    |
| 真折射 / 色散 / 梯度透射 | **无**                                 | 需要原生 GPU 方案                                         |

**结论（如实声明）**：纯 CSS 无法实现参考图的真实透射与边缘折射。CSS 侧只能做
「分层材质 + 高光 + 内渐变」的近似，降级方案必须标注 `data-glass="css-fallback"`，
不得冒充真实折射。

### 5.2 原生方案：alphamerics/liquid-glass（评估结论：推荐路线）

[alphamerics/liquid-glass](https://github.com/alphamerics/liquid-glass)（MIT，Windows-only）：

- **架构**：D3D11 + DirectComposition 子窗口叠在透明 overlay 之下；Windows Graphics
  Capture 捕获主显示器；HLSL shader 合成（折射、dual-Kawase 模糊、色散、tint、capsule SDF、reveal 动画，约 30 个实时参数）。
- **Tauri 2 集成**：一个 `GlassSurface::create(hwnd, config)` 调用；只要求 HWND，无 Tauri 依赖。
- **成本控制**：`glass-broker.exe` 会话级单例——整个会话只有一份捕获与模糊管线，多玻璃窗口共享（NT-handle 分发），新增窗口零额外捕获。
- **自捕获防护**：`WDA_EXCLUDEFROMCAPTURE` 排除自身 UI，无递归捕获问题。
- **共享材质**：`material.json` 全会话统一材质参数——与我们的 Token 集中管理原则同构。
- **要求**：透明无边框窗口、`--force-device-scale-factor=1`（DPI 注意）、`WS_EX_LAYERED`、随包发布 broker exe；Win10 1903+ / Win11。

**已知代价与风险**（评估时记录）：仅 Windows（macOS/Linux 走降级）；DPI 缩放需要物理像素
对齐策略；多显示器需要验证捕获目标选择；HDR 与 GPU 性能需真机测量；窗口移动时需 `sync_bounds`。

### 5.3 分层落地策略（每一层明确标注，不冒充）

| 档位             | 条件                        | 行为                                                            | 标注                                        |
| ---------------- | --------------------------- | --------------------------------------------------------------- | ------------------------------------------- |
| **Native**       | Windows + liquid-glass 可用 | 交互层真折射玻璃（L1 面板、dock、菜单），内容层仍是 Standard 卡 | `data-glass="native"`                       |
| **Vibrancy**     | Windows，broker 不可用      | Mica/Acrylic + CSS 高光层                                       | `data-glass="vibrancy"`                     |
| **CSS fallback** | 非 Windows / 降级           | 现有三档 CSS 玻璃 + 内渐变近似                                  | `data-glass="css-fallback"`（显式，不冒充） |

设计 Token 三档共用同一套语义名——换档只换 token 值，组件代码零改动。

**Native 档的真机验证结论（2026-12-08，第四阶段）**：真折射已经在本机跑通——
玻璃面（D3D11 + Windows Graphics Capture）叠在浮窗宿主之下，面板 DOM 浮在玻璃之上，
桌面像素从面板后面透出来，边缘有折射与色散。**浮窗宿主与玻璃面共用同一个矩形**，
玻璃的圆角与面板的 `--radius-3xl`（20px）对齐——圆角值两边必须一致，
否则玻璃会横切面板自己的圆角。

两个实现约束写在这里，因为它们直接决定视觉结果：

- **捕获亲和性**：宿主默认带 `WDA_EXCLUDEFROMCAPTURE`，因此**面板不会出现在任何屏幕捕获里**
  （玻璃采样的是显示器，宿主不能被自己采进去）。截图验证必须开 `MINDS_GLASS_CAPTURABLE=1`，
  否则截出来的是"没被拍到"，不是"没画出来"。
- **玻璃形状由 shader 参数决定**：`capsule_radius` 是归一化圆角（相对表面高度），
  默认值 0.5 是一整颗胶囊。用 `set_shader_params_keeping_corner` 推参数，
  整块覆盖会把这个值打回默认。

### 5.4 实施顺序（后续批次）

1. **第二阶段**：Material/Typography/Spacing/Radius/Shadow/Motion Tokens 全量落 `theme.css`（三档位值表）；
2. **第三阶段**：单页视觉原型（导航玻璃 + 浮动工具栏 + 三种材质卡 + 按钮全状态 + 输入/开关/菜单/弹窗 + Agent 状态组件），先 CSS fallback 档；
3. **第四阶段**：真机验证——接入 alphamerics/liquid-glass（先 spike：transparent 窗口 + GlassSurface + broker），真实截图对比参考图（玻璃透射、边缘高光、可读性、风格统一）；**已完成**（见 §5.3）；
4. **第五阶段**：迭代打磨 + 截图回归检查（固定场景截图与参考图并排比对，纳入发布清单）——进行中；
5. **第六阶段（补）**：多显示器 / 混合 DPI / HDR 验收，以及 broker 在安装包中的分发。

## 6. 每类组件的设计原则（一句话版）

- 导航：玻璃属于它；内容区：玻璃不属于它；
- 数字是锚点，标签是注脚，永远成对；
- 强调色只出现在状态与数据上，装饰位置一律单色；
- 一个屏幕最多一层 Liquid Glass（交互层），叠两层就是杂乱；
- 任何动效回答「去掉它损失什么」，答不出就不做（§2 原则 2 的动效版）。

## 7. 2026-12-09 参考图落地（CSS 档）

按用户给的参考图升级 CSS 档：（2026-12-09 更正：曾在下缘叠一层强调色光冒充透射，已删除——透出的必须是真实壁纸，CSS 做不到，见 §5.1）内描边三段（顶亮、全周细线、底暗），弹窗阴影改为近 + 远两层。内容卡改为 `.glass-card`：更深的实体卡 + 1px 顶部高光，不是玻璃；数字用 `.glass-stat`（22px / 680 / 等宽数字），标签用 `.glass-label`。用量面板、命令面板、审批弹窗、所有下拉同时生效。原生 liquid-glass 层（真折射）不变，仍待真机调参。

## 8. 2026-12-09 原生层按参考图调参（复用现有 GlassSurface）

不新增渲染框架，只在 `native_glass.rs` 的 `reference_material()` 里调上游 `GlassShaderParams`，`set_shader_params_keeping_corner` 保留圆角：

| 目标（§1）                           | 参数                                                                                                        |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| 中心可读、壁纸透出                   | `blur_radius_texels 10`、`blur_samples 4`、深色 `glass_tint` + `tint_strength 0.62`                         |
| 透出的是壁纸本身的颜色（紫色环境光） | `vibrancy 0.7`、`vibrancy_saturation 0.45`                                                                  |
| 边缘折射、轻微色散                   | `refraction_strength 22`、`edge_band 0.22`、`chromatic_offset 1.1`                                          |
| 左上入光的高光边 + 背光侧接触阴影    | `outline_angle 225°`、`outline_strength 1.35`、`outline_mirror 0.35`、`rim_shadow_strength 0.5`、1px 暗外缘 |
| 打开不做气泡动画                     | `glass_fade 1.0`                                                                                            |

原生层改为**默认开启**（`MINDS_NATIVE_GLASS=0` 关闭）；仍只挂在快捷浮窗（Ctrl+Alt+K）。CSS 档不再叠任何颜色冒充透射。
