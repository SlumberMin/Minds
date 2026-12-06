# Agent ↔ UI 协议与前端栈：AG-UI · A2UI · CopilotKit · assistant-ui · Vercel AI SDK

> 这一组直接决定 Minds 的"渲染层如何与 Runtime 对话"。它们分两类：
>
> | 类型           | 回答的问题                    | 代表                          |
> | -------------- | ----------------------------- | ----------------------------- |
> | **运行时协议** | Agent 怎么把状态/事件推给前端 | AG-UI、Vercel AI SDK 的数据流 |
> | **生成式 UI**  | Agent 怎么"画"出界面          | A2UI、MCP Apps、Open-JSON-UI  |
> | **前端栈**     | 前端怎么把这些渲染成产品      | CopilotKit、assistant-ui      |
>
> 证据等级：【公开】官方仓库/文档。

---

## 一、AG-UI：Agent 到用户的运行时协议

> `ag-ui-protocol/ag-ui` · 1.0 定义 **31 个事件类型、8 个族** · 【公开】

### 1.1 定位

一句话：**Agent 是一个接受 `RunAgentInput` 并流回事件的 HTTP 端点**。

它明确把自己放在三协议体系里：

| 协议      | 职责                  |
| --------- | --------------------- |
| **MCP**   | 给 Agent 工具与上下文 |
| **A2A**   | Agent 与 Agent 协作   |
| **AG-UI** | 把 Agent 带到用户面前 |

并且它强调自己**不是**生成式 UI 规范：A2UI / MCP Apps / Open-JSON-UI 描述"显示什么 UI"，AG-UI 是"承载这些载荷的运行时协议"。

### 1.2 事件族（31 个）

| 族         | 事件                                                                                    |
| ---------- | --------------------------------------------------------------------------------------- |
| 运行与步骤 | `RUN_STARTED` `RUN_FINISHED` `RUN_ERROR` `STEP_STARTED` `STEP_FINISHED`                 |
| 文本消息   | `TEXT_MESSAGE_START` `TEXT_MESSAGE_CONTENT` `TEXT_MESSAGE_END` `TEXT_MESSAGE_CHUNK`     |
| 工具调用   | `TOOL_CALL_START` `TOOL_CALL_ARGS` `TOOL_CALL_END` `TOOL_CALL_RESULT` `TOOL_CALL_CHUNK` |
| 状态       | `STATE_SNAPSHOT` `STATE_DELTA`（JSON Patch）`MESSAGES_SNAPSHOT`                         |
| 推理       | `REASONING_START` `REASONING_MESSAGE_*` `REASONING_ENCRYPTED_VALUE` `REASONING_END`     |
| 活动       | `ACTIVITY_SNAPSHOT` `ACTIVITY_DELTA`                                                    |
| 子代理     | `SUBAGENT_STARTED` `SUBAGENT_FINISHED` `SUBAGENT_ERROR`                                 |
| 透传       | `RAW` `CUSTOM`                                                                          |

### 1.3 三个设计决策值得抄

**(1) 只有运行生命周期事件是必需的**

> "Only run lifecycle events are required, so a minimal agent emits just a few events."

这条极重要：协议不强迫实现者支持全部 31 个事件。Minds 的 Runtime Adapter 也应如此 —— **能力分级，而不是全有或全无**。

**(2) 状态用快照 + 增量双轨**

`STATE_SNAPSHOT` 给全量，`STATE_DELTA` 用 **JSON Patch** 给增量。这是长会话下唯一可扩展的做法。对比 OMP 的 `set_event_filter { messageUpdates: "delta" }`，思路一致。

**(3) 前端工具与共享状态**

`RunAgentInput` 同时携带"对话、前端提供的工具、共享状态、上下文"。意思是：**前端也能给 Agent 提供工具**。这正是 Minds 需要的 —— UI 的"打开面板"、"切换模型"这类动作应该作为工具暴露给模型。

### 1.4 传输

- 规范定义 **HTTP + SSE** 绑定；
- 另有 **HTTP + Protobuf** 二进制绑定；
- 传输无关，可用中间件适配其他来源。

### 1.5 对 Minds 的启示

| 结论                                                               | 落点                        |
| ------------------------------------------------------------------ | --------------------------- |
| 事件族划分（运行/文本/工具/状态/推理/活动/子代理）可作领域事件分类 | `packages/runtime-contract` |
| 快照 + JSON Patch 增量                                             | 会话与工作区状态同步        |
| 前端工具作为输入的一部分                                           | 让模型能驱动 UI 动作        |
| 能力分级而非全有全无                                               | 适配器能力位设计            |

---

## 二、A2UI：Agent 到 UI 的生成式界面

> `a2ui-project/a2ui` · Apache-2.0 · ~19.4k stars · 【公开】

### 2.1 核心主张

Agent 不生成 HTML/代码，而是生成**结构化数据**；宿主用自己的原生组件渲染（React / Angular / Lit / Flutter / SwiftUI / Jetpack Compose）。

关键收益是**信任边界**：文档明确说"disallow arbitrary executable code"，UI 是**经过校验的数据**，从而限制幻觉、保护敏感数据。

### 2.2 三层架构

```
推理层  模型在 A2UI skill 指导下输出 UI 描述（如 A2UI Express / decision tree）
   ↓
传输层  Agent SDK 解析、校验、展开宏，转成 wire-stable 的 Transport 消息
   ↓
渲染层  core（框架无关的内存表示）+ adapter（映射到原生组件）+ catalog（限定可用组件）
```

**catalog 是权限边界**：它"caps the widgets the agent is allowed to compose"。也就是说，Agent 只能在你给的组件清单里拼装。

### 2.3 与 AG-UI 的关系

- A2UI 管"画什么"；AG-UI 管"怎么传"。
- A2UI 的 UI 描述可以作为 AG-UI 的载荷传过去。
- CopilotKit 同时支持 AG-UI 1.0 与 A2UI 1.0（见下节）。

### 2.4 对 Minds 的启示

| 结论                                                  | 优先级                           |
| ----------------------------------------------------- | -------------------------------- |
| 生成式 UI 必须是"数据 + 白名单组件"，绝不能是任意代码 | P1（安全底线）                   |
| catalog 作为权限边界，可按 Agent / 场景切换           | P2                               |
| 同一份 UI 描述可跨平台渲染                            | 与 Tauri 的 WebView 目标天然契合 |

> Minds 已经有 WebView，不需要 A2UI 的"跨原生平台"卖点；但**"Agent 只能组合白名单组件"**这条约束对安全极其重要。

---

## 三、CopilotKit：把上面两层变成 React 产品

> `CopilotKit/CopilotKit` · 【公开】

### 3.1 架构

> "Users connect through CopilotKit's frontend SDKs and Copilot Runtime, **over AG-UI**, to your agents."

即：**CopilotKit = 前端 SDK + Runtime，底座是 AG-UI**。

### 3.2 三个核心能力

| 能力          | 说明                                                                                  |
| ------------- | ------------------------------------------------------------------------------------- |
| **前端工具**  | Agent 通过你写的代码在应用内行动                                                      |
| **共享状态**  | "a single state layer that both the agent and your UI read and write in real time"    |
| **生成式 UI** | 三档：Controlled（Agent 从注册组件里选）/ Declarative（A2UI）/ Open-ended（MCP Apps） |

### 3.3 生成式 UI 的三档分层很实用

这是我认为最值得抄的产品判断：

| 档位            | 机制                                                              | 适用                |
| --------------- | ----------------------------------------------------------------- | ------------------- |
| **Controlled**  | Agent 只能从**已注册组件**里选，通过 AG-UI tool call / state 触发 | 产品内稳定场景      |
| **Declarative** | A2UI 规范，结构化描述                                             | 需要 Agent 自由组合 |
| **Open-ended**  | MCP Apps                                                          | 第三方扩展          |

对 Minds 的意义：**默认应该是 Controlled**（可预测、可审计），只在明确需要时才放开到 Declarative。

### 3.4 API 现状

- 主 hook 是 `useAgent`（`@copilotkit/react-core/v2`），可 `agent.setState(...)`；
- 组件 `CopilotKitProvider`、`CopilotSidebar`；
- 包：`@copilotkit/react-core`、`@copilotkit/runtime`（均有 `/v2`）。

> 注意：README 中 `useCopilotAction` / `useCoAgent` 已不是文档主推，v2 转向 `useAgent` 与"前端工具"。这提示：**这类前端栈的 API 变动很快**，Minds 不应把核心架构押在某个库的具体 hook 上。

---

## 四、assistant-ui 与 Vercel AI SDK

### 4.1 assistant-ui【本机】

> `assistant-ui/assistant-ui` · TS/React · YC 背景 · 【本机】已克隆

自述："**the frontend library for AI agents**"，"The UX of ChatGPT in your React app"。

它的 monorepo 包结构透露了它的野心（`packages/`）：

| 包                            | 作用                           |
| ----------------------------- | ------------------------------ |
| `core` / `react`              | 核心与 React 绑定              |
| **`acp`**                     | **Agent Client Protocol 支持** |
| `ai-sdk`                      | Vercel AI SDK 适配             |
| **`assistant-stream`**        | 自有的流式协议                 |
| `agent-launcher`              | 启动 Agent                     |
| `cli` / `create-assistant-ui` | 脚手架                         |
| `cloud` / `diagrammatic`      | 托管与可视化                   |

**关键判断**：它不只做组件，还在做**协议适配层**（`acp` + `ai-sdk` + `assistant-stream`）。这说明 Agent UI 库正在从"组件库"演进为"协议适配 + 组件"两层。

> 对 Minds：`acp` 包的存在再次印证 **ACP 是 Agent 前端的公共接口**。但 Minds 的前端要自研视觉，所以**不直接采用 assistant-ui 的组件**；可参考它的协议适配分层（一个后端接口 → 多协议适配 → 统一组件）。

### 4.2 Vercel AI SDK【公开】

| 定位     | 说明                                                    |
| -------- | ------------------------------------------------------- |
| 模型抽象 | 统一 40+ Provider 的调用接口                            |
| UI 流    | `useChat` + UI message stream（消息分块、工具调用内联） |

**对 Minds 的判断**：模型调用由 OMP 负责，**不需要 AI SDK 的模型层**。唯一可借鉴的是它的 **UI message stream** 设计：把"文本增量、工具调用、工具结果"统一成一条可分块的流，前端按块渲染。

> 这与 AG-UI 的 `TEXT_MESSAGE_CHUNK` / `TOOL_CALL_CHUNK` 是同一思路。Minds 的领域事件应包含"chunk"概念，而不是只发完整消息。

> 结论：这两个**不进入 Minds 的技术栈**，只作设计参考。这与项目原则一致：不为追新引入依赖。

---

## 五、对 Minds 的整体结论

### 5.1 分层建议

```
┌──────────────────────────────────────────────┐
│ 渲染层（React）                               │
│   Controlled 生成式 UI（白名单组件）           │
│   ↑ 只认 Minds 领域事件                       │
├──────────────────────────────────────────────┤
│ 领域事件层（packages/runtime-contract）        │
│   借鉴 AG-UI 的事件族划分                     │
│   快照 + JSON Patch 增量                      │
│   前端工具作为输入的一部分                     │
├──────────────────────────────────────────────┤
│ Runtime 适配层（Rust）                        │
│   OMP RPC → 领域事件（Phase 1）               │
└──────────────────────────────────────────────┘
```

### 5.2 三条硬约束

1. **Agent 永远不能生成可执行代码**来驱动 UI；只能组合白名单组件（A2UI 的 catalog 思想）。
2. **状态同步必须有快照 + 增量**，否则长会话不可扩展（AG-UI 的 `STATE_SNAPSHOT` / `STATE_DELTA`）。
3. **能力分级**：最小实现只需生命周期事件，其余按 Runtime 能力开启（AG-UI 的"only run lifecycle events are required"）。

### 5.3 不采用

| 项                                 | 原因                                                              |
| ---------------------------------- | ----------------------------------------------------------------- |
| 直接引入 CopilotKit / assistant-ui | 视觉与交互要自研；API 变动快                                      |
| 引入 Vercel AI SDK                 | 模型调用由 OMP 负责，重复                                         |
| 直接实现 AG-UI / A2UI 协议         | Minds 用 Tauri IPC，不需要 HTTP/SSE；**借鉴事件模型而非协议本身** |
