# ADR-0020 Task Contract 与 Evidence Gate

> 2026-12-13 更新。会话模板、注入时机与证据展示以 [ADR-0031](0031-session-prompt-and-evidence.md) 为准。

状态：已接受（2026-12-11）

## 背景

模型口头宣称“测试通过”不能算证据。证据门禁只认结构化证据（架构方案 §6）。

## 决策

- 新增 crate `minds-verification`：`checks`（从 src-tauri 下沉的预置检查与改动审查，命令层保留薄 Tauri 包装，Q4-A）、`gate`（声明→证据判定）、`reports`（vitest JSON 与 cargo test 结果行的结构化 tally 解析，不解析自由文本生成结论）。
- EvidenceGate 与 TraceObserver 并列成观察者，在回合结束时判定：声明有零退出码/结构化报告/git diff 才算满足；证据时间晚于声明为 Stale；无证据为 Missing；失败证据为 Contradicted。识别不了的证据降级 Missing 而非 Contradicted。
- 默认强度 advisory（Q3-A 先行）：只在事件流追加一条 Notice 显示判定，不拦截、不注入缺口提示、不阻断回合。基线（Phase 2）后评估切 nudge。
- 证据只认退出码、结构化报告、git diff 与 trace span；模型自述（span 文本）永不构成证据。

## 后果

- 门禁误判成本低（只显示），但对谎报的约束力要等基线数据后再增强。
- checks 下沉让无头评测（Phase 2）可以直接复用同一套检查。

## 备选

block 模式（会话不标“完成”）：误判会直接打断用户流程，基线建立前不采用。
