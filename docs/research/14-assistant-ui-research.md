# assistant-ui 对话系统模式研究

> 2026-12-10 · 研究 [assistant-ui](https://github.com/assistant-ui/assistant-ui) 的对话系统架构，提取可借鉴模式。

---

## 1. 项目概览

Y Combinator 支持的 TypeScript/React 开源库，用于构建 AI 聊天界面。Monorepo 含 69 个包，支持 React / React Native / Vue / Solid / Terminal。

---

## 2. 核心数据模型

### Thread 是树，不是列表

每条消息记录 `parentId`，共享 parent 的消息互为分支。显示从根到头的一条路径。

```json
{
	"messages": [
		{ "id": "m1", "parentId": null, "role": "user" },
		{ "id": "m2", "parentId": "m1", "role": "assistant" },
		{ "id": "m3", "parentId": "m2", "role": "user" },
		{ "id": "m3b", "parentId": "m2", "role": "user" }
	],
	"headId": "m3"
}
```

**对 Minds 优先级：HIGH** — Minds 目前无分支功能。

### 消息结构：Parts 数组

```typescript
{
  role: "assistant",
  status: { type: "complete", reason: "stop" },
  content: [
    { type: "reasoning", text: "..." },
    { type: "tool-call", toolCallId: "call_1", toolName: "bash",
      args: { command: "ls" }, result: { stdout: "..." } },
    { type: "text", text: "目录内容如下…" }
  ]
}
```

**Part 类型三类：**

| 类别     | 类型                                                | 用途                            |
| -------- | --------------------------------------------------- | ------------------------------- |
| 内容     | `text`, `image`, `file`                             | 人或模型读取的内容              |
| 模型输出 | `reasoning`, `source`, `tool-call`, `generative-ui` | 思考、引用、工具调用、生成式 UI |
| 自定义   | `data`                                              | 应用特定，按 `name` 键控        |

**对 Minds 优先级：HIGH** — 当前自定义 Markdown 解析器产出扁平文本模型，Parts 模型可启用工具 UI、推理显示、生成式 UI。

### 消息状态

四种：`running`（内容到达中）、`complete`（完成）、`incomplete`（提前停止）、`requires-action`（等待工具结果或用户审批）。

---

## 3. 关键模式

### 行级虚拟化（非消息级）

使用 `@tanstack/react-virtual`。关键洞察：**虚拟化行，不是消息**。一个 Agent 回合常是一条消息含推理 + 数百工具调用。

`createThreadRowsSelector` 将 thread 扁平化为行：

- `"message"` 行：每条 user/system 消息
- `"part"` 行：assistant 消息的每个顶层 part 分组
- `"turn-end"` 行：每回合结束标记

使用 padding spacer（非绝对定位），保持 `position: sticky` 可用。

**对 Minds 优先级：HIGH** — 直接解决长对话性能问题。

### 工具调用状态生命周期

```
running → requires-action → complete / incomplete
```

三种人机交互机制：

| 机制          | 暂停点                               | 回答方式                        |
| ------------- | ------------------------------------ | ------------------------------- |
| Human tool    | 无执行器，UI 提供结果                | `addResult(result)`             |
| Interrupt     | 前端 `execute` 等待 `human(payload)` | `resume(value)`                 |
| Approval gate | Runtime 暂停工具调用                 | `respondToApproval({approved})` |

**对 Minds 优先级：HIGH** — 比当前交互卡片更结构化。

### "留收据" UX 模式

审批决策后，控件替换为决策记录（不是隐藏，而是显示发生了什么）。

**对 Minds 优先级：MEDIUM-HIGH** — 改进交互卡片 UX。

### 消息分支

完整支持。编辑或重新生成创建新分支，不删除任何内容。`BranchPickerPrimitive` 提供 Previous/Number/Count/Next。

**对 Minds 优先级：HIGH** — 明确缺失的功能。

### `content-visibility: auto` CSS

对屏外消息使用 CSS `content-visibility: auto` + `contain-intrinsic-size` 跳过绘制，而非完整虚拟化。

**对 Minds 优先级：MEDIUM** — 快速性能收益，低实施成本。

### 生成式 UI

两种模式：

1. **present 工具**：模型从预定义组件词汇表中发送 JSON 树（35 种默认组件）
2. **Spec 模式**：模型构建 UI 为 JSON Patch 流

**对 Minds 优先级：MEDIUM** — 强大但复杂，当前交互卡片已覆盖部分场景。

### 自动滚动

- 新内容流入时自动滚动到底部（仅当用户未手动上滚）
- 展开折叠暂停自动滚动
- 滚回底部恢复
- `turnAnchor`: `"top"` 或 `"bottom"`

**对 Minds 优先级：MEDIUM** — 已有 scroll-follow，可借鉴展开暂停行为。

---

## 4. 不适合 Minds 的部分

| 方面                        | 原因                                |
| --------------------------- | ----------------------------------- |
| Runtime 抽象层              | Minds 有自己的 OMP runtime contract |
| 完整组件库                  | Minds 有自己的设计系统和 token      |
| CLI 脚手架                  | Tauri 桌面应用不需要                |
| 框架适配器                  | Minds 通过 OMP 连接                 |
| `"use generative"` 编译指令 | Next.js/Vite 特定，过于复杂         |

---

## 5. 实施建议

| 模式                       | 优先级      | 工作量 | 改进                  |
| -------------------------- | ----------- | ------ | --------------------- |
| 行级虚拟化                 | HIGH        | 高     | 长对话性能            |
| 消息分支（树模型）         | HIGH        | 中     | 编辑/重新生成不丢数据 |
| Parts-based 消息模型       | HIGH        | 中     | 启用工具 UI、推理显示 |
| 工具调用状态生命周期       | HIGH        | 低     | 更好的工具调用渲染    |
| "留收据" UX                | MEDIUM-HIGH | 低     | 决策后交互卡片 UX     |
| `content-visibility: auto` | MEDIUM      | 低     | 屏外消息性能          |
| 生成式 UI 词汇表           | MEDIUM      | 高     | Agent 组合交互组件    |
