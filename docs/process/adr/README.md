# 架构决策记录（ADR）

记录会影响全局长期的技术决策。新建 ADR 时复制模板，编号递增，**状态只进不退**：提议 → 已采纳；（被取代时标注替代者）。

| 编号                                            | 标题                                             | 状态   | 日期       |
| ----------------------------------------------- | ------------------------------------------------ | ------ | ---------- |
| [0001](0001-integrate-omp-via-official-rpc.md)  | 以官方 RPC 集成 OMP，不打补丁                    | 已采纳 | 2026-12-06 |
| [0002](0002-host-layer-in-rust.md)              | Host 层落在 Rust，不引入 Node 宿主进程           | 已采纳 | 2026-12-06 |
| [0003](0003-incremental-migration-baseline.md)  | 以 omp GUI 为渐进迁移基线，OMP Studio 为设计参考 | 提议   | 2026-12-06 |
| [0004](0004-runtime-acquisition.md)             | Runtime 获取策略                                 | 提议   | 2026-12-06 |
| [0005](0005-vendor-official-rust-rpc-client.md) | Vendoring OMP 官方 Rust RPC 客户端               | 提议   | 2026-12-06 |
| [0006](0006-engineering-standards.md)           | 工程规范基线                                     | 已采纳 | 2026-12-06 |
| [0007](0007-public-release-scope.md)            | 公开发布的范围与单色视觉                         | 提议   | 2026-12-07 |
| [0008](0008-correct-ui-request-shape.md)        | UI 请求形状修正                                  | 已接受 | 2026-12-07 |
| [0009](0009-content-security-policy.md)         | 内容安全策略                                     | 已接受 | 2026-12-07 |
| [0010](0010-liquid-glass-visual-direction.md)   | Liquid Glass 视觉方向（参考图优先 + 原生渲染）   | 已接受 | 2026-12-08 |
| [0011](0011-native-liquid-glass-surface.md)     | 原生 Liquid Glass 表面（Windows D3D11 上游接入） | 提议   | 2026-12-08 |
| [0012](0012-host-side-approval-review.md)       | 审批裁决由宿主复核                               | 已采纳 | 2026-12-09 |
| [0013](0013-session-state-query-and-replay.md)  | 会话状态可查询，并按会话重放批次                 | 已采纳 | 2026-12-09 |
| [0014](0014-unified-engine-status.md)           | 引擎状态由宿主统一回答，渲染层只有一处读取       | 已采纳 | 2026-12-09 |
| [0015](0015-apple-tint-and-vibrant-chrome.md)   | 引入一个系统强调色，外壳改为可透的材质           | 已采纳 | 2026-12-09 |
| [0016](0016-agent-expression-system.md)         | Agent Expression System 的视觉边界               | 已采纳 | 2026-12-11 |
| [0017](0017-tool-gateway.md)                    | 单一工具装配与 ToolGateway 统一执行入口          | 已采纳 | 2026-12-11 |
| [0018](0018-unified-security-decision.md)       | 统一路径审批与工具权限的决策点                   | 已采纳 | 2026-12-11 |
| [0019](0019-layered-policy-and-injection.md)    | 五层提示词与 OMP 注入通道                        | 已采纳 | 2026-12-11 |
| [0020](0020-task-contract-and-evidence-gate.md) | Task Contract 与 Evidence Gate                   | 已采纳 | 2026-12-11 |
| [0023](0023-repo-map-and-code-intel.md)         | Repo Map 与代码智能                              | 已采纳 | 2026-12-11 |
| [0024](0024-memory-storage.md)                  | 记忆存储 · Markdown 真相源 + SQLite FTS5         | 已采纳 | 2026-12-11 |
| [0029](0029-memory-extraction-approval.md)      | 会话后记忆提取与写入审批                         | 已采纳 | 2026-12-11 |
| [0030](0030-capability-aware-prompt.md)         | 能力感知的系统提示词组合                         | 已采纳 | 2026-12-11 |
| [0031](0031-session-prompt-and-evidence.md)     | Minds 会话模板、逐轮预算与证据展示               | 已采纳 | 2026-12-13 |
| [0032](0032-live-permissions-and-tray.md)       | 会话权限的生效时机与窗口生命周期                 | 已采纳 | 2026-12-13 |
| [0033](0033-session-reconnect.md)               | 在原对话切换权限并确认思考深度                   | 已采纳 | 2026-12-13 |
| [0034](0034-parallel-sessions.md)               | 并行会话的归属、退出确认和并发上限               | 已采纳 | 2026-12-17 |

## 模板

```markdown
# ADR-NNNN 标题

- **状态**：提议 | 已采纳 | 已取代（→ ADR-MMMM）
- **日期**：YYYY-MM-DD

## 背景

## 决策

## 依据

## 后果

## 备选方案
```
