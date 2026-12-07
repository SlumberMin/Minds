# ADR-0008：按真实协议修正 `UiRequest` 的 form 与 ask

> 状态：已采纳（2026-12-07）
> 背景任务：Phase 1 线 B（B3/B4）
> 影响：`packages/runtime-contract`、`crates/runtime`、`crates/runtime-synthetic`、对话视图

## 背景

线 A 的领域模型是在没有安装 OMP 的情况下写出来的，`UiRequest` 的 `form` 与 `ask` 两个变体是按
"看起来合理"猜的：

| 变体   | 线 A 的猜测                       | OMP 实际发送                                                                             |
| ------ | --------------------------------- | ---------------------------------------------------------------------------------------- |
| `form` | `fields: string[]`（字段名列表）  | `html: string`：完整 HTML `<form>`（`ask` 工具与 `ui.formDialog` 共用这一种，无 opt-in） |
| `ask`  | `questions: string[]`（问题文本） | `questions: [{ id, question, options[], multi, recommended, header? }]`                  |

线 B 读 vendored 客户端的 `wire.rs` 与 `docs/rpc.md` 时发现两者都对不上。继续按猜测实现，会在
接入真实 Runtime 时被迫在适配器里丢掉信息（选项、多选、推荐项、表单控件约束），或者发明第二套
类型 —— 两者都违反"领域类型是唯一事实"。

## 决定

按真实协议修正领域模型：

1. **`form` 携带 `html: string`**。OMP 的 `ask` 工具**只**发 `form`（文档明言"不再逐个字段走
   select / input / editor"），所以不修正就等于问询功能不可用。
2. **`ask` 携带结构化问题**：`{ id, question, options: string[], multi: boolean, recommended: number | null, header: string | null }`。
   选项与推荐项是回答依据，不能丢。
3. **没有表单渲染器的宿主必须回 cancel**（协议明文要求），并把它作为可见诊断报给用户，而不是静默挂起。
   Minds 在 B4 阶段就先按这条实现 `form`：回 cancel + `Notice`。
4. `select` 的 `options` 与 `confirm` 的 `message`、`input` 的 `placeholder`/`secret`、`editor` 的
   `prefill` 与协议一致，已存在的变体只做字段名对齐。

## 不做的事

- **不引入 HTML 渲染器**来显示 `form`。渲染模型产出的任意 HTML 是注入面，而且 `data` 回执必须满足
  `required` / `min` / `pattern` 等约束，协议要求宿主编译期就校验（"hosts must enforce the form's
  constraints before sending"）。这件事需要独立的表单模型与校验器，属于 B4 的后续任务，不在本次
  用一个不安全的捷径糊过去。
- 因此 **`ask` 工具在完成表单渲染器之前不可用**。这是已知限制，写进 `runtime-adapter.md`，
  而不是假装支持。

## 后果

- 线 A 的 `interactions.json` 剧本与交互卡片要跟着改：`form` 卡片从"字段列表"变成"暂不支持，可跳过"。
- 契约测试的 fixture 与两边的解析器同步更新，`fixtures.rs` 与 `validate.test.ts` 会立刻发现遗漏。
- 合成适配器仍可驱动 `ask` / `form` 的**空态**（用于验证 UI 的降级路径），只是不再伪装成字段编辑。

## 为什么现在做

线 B 的前提就是把 OMP 的弱契约关在适配器内。如果领域模型一开始就失真，适配器只能靠丢弃信息
来"适配"，那这层抽象等于没有。越早修正代价越小 —— 现在只有两个 fixture 和一个卡片受影响。
