# Agent Expression System（AES）— Phase 0 研究与接入方案

> 状态：Phase 0 完成（2026-12-11），未修改任何代码。
> 参考仓库浅克隆于 `.research/aes/`（已 gitignore）。下文「已核实」均来自实际源码阅读；「未核实」单独标出。

## 1. 参考项目对比

| 项目                                  | 实现技术                                                 | 核心能力                                                                                                                                                                                                                                                                                       | 可复用组件                                                                            | 许可证                                                                                                        | MINDS 借鉴价值                                                                                                                                      |
| ------------------------------------- | -------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| thinking-orbs（Schoolees @`c5f4c35`） | 纯 Canvas 2D，零运行时依赖，3749 行 TS                   | 9 种状态（idle / working / connecting / searching / solving / listening / composing / responding / shaping）；点阵球体做真 3D 投影与 z 排序；`pause/resume/destroy`；`IntersectionObserver` + `visibilitychange` 停帧；`prefers-reduced-motion` 冻结；DPR 上限 2；主题沿祖先 `data-theme` 解析 | `engine/core.ts` 的 `fibDir` / `makeProj` / `paint`；`thinking-orb.ts` 的生命周期骨架 | MIT（Jakub Antalik 原作 + Schoolees 改编，NOTICE.md 要求两者署名）                                            | **最高**。渲染循环与生命周期纪律直接吸收；投影原语可改写复用。状态集合与 MINDS 不同（没有 success / error / attention / celebrate），所以不整包引入 |
| voiceorbs（@`8b27999`）               | React + CSS / WebGL / three，Next 站点                   | 统一的 `OrbProps` / `OrbState`，15+ 种外观共用一套协议；`createStateMix` 用指数逼近做多状态权重混合，`blendStates` 按权重插值参数表；`useOrbAnimator` 把每帧数据写进 `frameRef`，不触发 React 重渲染；`observeActivity` 处理可见性；`levelRef` 接入音频                                        | `orb-state.ts` 的权重混合思路、`use-orb-animator.ts` 的 ref 驱动循环                  | MIT（Alexis Munoz）。依赖里 three、`@paper-design/shaders-react` 我们不引入                                   | **高**。状态过渡改用「权重混合」而不是硬切；「外观可替换、协议唯一」是 Personality 的模板                                                           |
| blobstudio（@`8fa892a`）              | React + SVG 点集形变，2709 行 faceEngine                 | 25 种表情 × 40 种状态；形变用弹簧（`transitionMs` 换算成刚度，`spring / smooth / snappy` 三种手感）；序列步骤带校验；`effects.ts` 会告诉用户某个效果为什么被关掉                                                                                                                               | **无**                                                                                | **仓库里没有 LICENSE，`package.json` 也没有 license 字段，按默认版权处理**                                    | 只借鉴设计思想：情绪转成参数（不是逐帧画）、弹簧以手感参数化、关闭效果要说明原因（Preferences 可以照做）。一行代码都不复制                          |
| APEX-UI（@`a8732fa`）                 | Next + SVG 光环 + CSS 动画类 + three / R3F（ApexCore3D） | 中心光球、多层环（模糊发光层 + 亮线层）、顺时针 / 逆时针轨道、`data-state` 驱动 CSS                                                                                                                                                                                                            | SVG 环的分层结构                                                                      | MIT（Ruben Mouradian）；`ShaderBackground.jsx` 和 `ApexOverviewPanel.tsx` 来自 21st.dev，原作者不明，**排除** | 中。借鉴 Core / Halo / Orbit 的分层与 SVG / CSS / 3D 的分工。three 不引入。它的 SVG `filter` 模糊发光与我们「不做发光边框」的规则冲突，不照搬       |
| react-ai-avatar（@`6b567ff`）         | React + SVG 图层契约，可选 three / VRM / DiceBear        | `ContractAvatar`：任何实现 `#rra-*` 钩子的 SVG 都能被同一个 runtime 驱动；`AvatarStateContext` 让子外观继承状态                                                                                                                                                                                | 契约模式                                                                              | Apache-2.0（复用必须带 NOTICE）                                                                               | 中。「渲染器只认契约」直接对应我们的 Renderer 接口。代码不复用                                                                                      |
| rive-react（4.43.0，@`cd58ae2`）      | WASM 运行时（`@rive-app/canvas` 2.59）                   | 状态机、`useStateMachineInput`、Trigger、ViewModel 数据绑定                                                                                                                                                                                                                                    | `useStateMachineInput` / `useViewModelInstanceTrigger`                                | MIT                                                                                                           | 作为**后续可选渲染器**。第一版不引入：要多加一个 WASM 依赖，需要设计师产出 `.riv` 资源，而且 CSP 和离线加载还要单独验证                             |
| Motion（已安装 `motion@15.0.2`）      | —                                                        | 弹簧、`AnimatePresence`、布局动画                                                                                                                                                                                                                                                              | —                                                                                     | MIT                                                                                                           | 只用在文案过渡、表面出入场和 Dock 微交互上。**不用来驱动每帧粒子**。目前只有 `settings-view.tsx` 在用，不新增其他动画库                             |

### 1.1 复用范围结论

- **改写复用（需登记 THIRD-PARTY-NOTICES）**：thinking-orbs 的投影 / 点阵原语（MIT，署名 Jakub Antalik 与 Schoolees），以及 voiceorbs 的状态权重混合（MIT，署名 Alexis Munoz）。两者都是几十行规模的改写，不建 vendor 副本。
- **只借鉴思想**：blobstudio（无许可证）、APEX-UI（分层思路；21st.dev 部分排除）、react-ai-avatar（契约模式）。
- **不引入**：three、R3F、`@paper-design/shaders-react`、Rive（推迟）。
- 参考仓库里的图片、字体、`.riv`、视频素材一律不使用。

## 2. 与 MINDS 现有规则的冲突（需要 ADR-0016 决策）

| 需求                          | 冲突的现行规则                                                               | 建议                                                                                                                                   |
| ----------------------------- | ---------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| Greeting / Celebrate 的粒子   | `motion.md` §5 禁止「粒子场」「成功彩屑」                                    | 粒子**只存在于 Agent Core 画布内部**，属于光球的物质，不铺页面、不飞出边界、没有彩色碎片。§5 补一句「Agent Core 内部点阵不属于粒子场」 |
| Creative 个性的紫色 / 暖色    | README §3、§4：不用蓝紫 AI 渐变；中性灰阶 + 一个 `--tint`                    | 个性色只作为**光球自身的单色色相**（OKLCH token，例如 `--aes-hue-*`），不做双色渐变、不染界面。默认 Rational 跟随 `--tint`             |
| Attention 琥珀色 / Error 红色 | 无裸色值                                                                     | 复用现有 `--warning` / `--destructive` 语义 token                                                                                      |
| 光环「高光扩散」              | 禁止霓虹发光、发光边框                                                       | 用不透明度和尺寸表达能量，不用 `filter: blur` 或 `drop-shadow` 发光                                                                    |
| Optional Glass Surface        | 真玻璃来自原生 D3D11 broker（ADR-0011），WebView 里的 blur 不算 Liquid Glass | 只有在宿主提供原生玻璃层的位置（浮动面板）才叠玻璃；其他地方用 Standard 材质。**不用渐变球加 CSS blur 冒充玻璃**                       |

## 3. MINDS 现状审计

- 唯一的事件形状是 `packages/runtime-contract` 的 `RuntimeEvent`。OMP wire 类型只出现在 `crates/runtime-omp`，所以「接入 OMP Adapter」实际上就是消费 `RuntimeEvent`，**不需要改 Rust，也不需要改 OMP 协议**。
- `conversation-state.ts` 的 `reduceConversation` 已经能给出可信事实：`turn-yielded.status`（completed / aborted / failed）、`ToolCallEvent.exitCode / error`、`ui-requested`、`stopped.reason`、`notice.level`。
- 现有动画基础：Motion token（`--motion-*` / `--ease-*`）、若干 `prefers-reduced-motion` 媒体查询、三点呼吸球（对话等待中）、`RuntimeStatusDot`（用形状而不是颜色表达状态，这条原则 AES 继承）。
- 没有全局 RAF 调度器，没有可见性管理，没有动画偏好存储。
- 2026-12-10 日志记录过 `backdrop-filter` 在 WebView2 下掉帧的问题，AES 不使用实时模糊层。

## 4. 架构与落位

```
packages/expression/            纯 TS，无 React、无 Tauri、对 OMP 零感知
  protocol.ts                   AgentExpression / ExpressionEvent / Trust
  registry.ts                   表达定义：类别、持续或瞬时、优先级、默认时长、渲染参数
  scheduler.ts                  优先级、打断、合并、防抖、冷却、回落 idle（纯函数 + 时钟注入）
  resolver.ts                   事件 + Agent 个性 + 偏好 → 播放指令
  messages.ts                   文案池（与动画分离，按表达 × 语气抽取）
  personality.ts                rational / creative / minimal / custom 参数表
  runtime-bridge.ts             RuntimeEvent → ExpressionEvent（只读，不回写任务状态）
apps/desktop/src/features/expression/
  model/expression.store.ts     Zustand：每个 agent/session 的当前表达（低频）
  model/preferences.store.ts    开关 / 强度 / 频率
  ui/agent-core.tsx             Canvas（Core + Particles）+ SVG（Halo / 勾形）
  ui/engine/*.ts                帧循环、权重混合、各表达的绘制器
  ui/expression-surface.tsx     Core / Dock / Task / Notification 四种尺寸
  ui/playground.tsx             仅在 dev:web 下通过 ?playground=expression 打开
```

帧数据走 ref，React 只在表达切换时渲染（参照 voiceorbs）。Asset Manager 和 Expression Studio 在第一版只保留接口（`renderer: "canvas" | "rive"`）。

## 5. 协议与可信度

在需求草案的基础上增加以下字段：`id`、`timestamp`、`trust: "fact" | "claimed"`。

- `fact`：由 `runtime-bridge` 根据 `RuntimeEvent` 推导。只有这一类能触发 success / celebrate / error。
- `claimed`：Agent、扩展或用户主动请求的表达。只允许 greeting / thinking / idle，并且强度最高到 `normal`。请求 success、celebrate 或 error 会被降级为 thinking 或直接丢弃，同时记日志。
- `minds.expression.play()` 对外只产生 `claimed` 事件，没有任何途径产生 `fact`。

## 6. 真实事件映射

| RuntimeEvent                                                                         | 表达             | 说明                                                                     |
| ------------------------------------------------------------------------------------ | ---------------- | ------------------------------------------------------------------------ |
| `bound`（会话首次绑定）                                                              | greeting         | 同一会话只出现一次，冷却 30 分钟                                         |
| `turn-started` / assistant `message-updated`                                         | thinking         | 持续状态，流式过程中不重复触发                                           |
| `tool-call` started / updated                                                        | working          | 强度跟随并发工具数                                                       |
| `tool-call` requires-action、`ui-requested`                                          | attention        | 持续到请求被答复                                                         |
| `turn-yielded` completed，且本回合没有工具报错（`error` 为空，`exitCode` 为 0 或空） | success          | 防抖 800ms                                                               |
| `turn-yielded` completed，但有工具失败                                               | idle             | 不庆祝，也不误报错误                                                     |
| `turn-yielded` failed、`stopped` crashed、`notice` error                             | error            | 必须和真实错误文本一起展示，文案取自 `notice.message`                    |
| `turn-yielded` aborted、`session-settled`                                            | idle             | —                                                                        |
| celebrate                                                                            | 第一版不自动触发 | 后续只在可验证的里程碑上触发（例如测试类工具从失败转为通过），每会话冷却 |

## 7. 调度规则

优先级：error = attention > celebrate > success > working > thinking > greeting > idle。

- 高优先级打断低优先级。瞬时表达（greeting / success / celebrate / error 的入场）结束后，回到「当前持续状态」，而不是直接回到 idle。
- 同一表达在 250ms 内重复出现时合并。success 和 celebrate 有防抖与冷却。
- Scheduler 只输出播放指令，读不到也写不了会话 store。
- 渲染抛错时由 `ViewBoundary` 兜底，降级为静态圆点，不影响 Runtime。

## 8. 性能与可访问性预算

- 每个表面一个 canvas，粒子上限：Core 160 / Dock 40 / Minimal 24。DPR 上限 2。
- idle 状态降到 15fps；Dock 处于不可见或窗口失焦时停帧。`IntersectionObserver` 加 `visibilitychange`。
- Reduced Motion 和「关闭动画」时，只渲染一帧静态形态，状态靠形状与文字传达。
- 卸载时清理 RAF、观察器和媒体监听。Vitest 验证 scheduler，happy-dom 验证生命周期清理。
- 对话流式输出、xterm、Monaco 所在区域不叠加动画层。

## 9. 后续阶段

1. **ADR-0016**：确认 §2 的五项规则修订。
2. **Phase 1**：`agent-core` 加 Playground（8 种表达 × 3 档强度 × 3 种个性，支持暂停 / 恢复），截图验收。
3. **Phase 2**：`packages/expression` 的协议、Registry、Scheduler、Resolver、文案池与单测。
4. **Phase 3**：`runtime-bridge` 接入会话事件，用 replay 脚本回放验证映射。
5. **Phase 4 / 5**：按需求文档执行。
