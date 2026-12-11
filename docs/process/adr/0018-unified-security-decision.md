# ADR-0018：统一安全决策点——路径审批与工具权限合并

- 状态：已采纳
- 日期：2026-12-11
- 依据：[intelligence-layer-architecture.md](../../architecture/intelligence-layer-architecture.md) §2 S8、§8 Q2（选 A）；ADR-0012

## 背景

路径审批（`runtime::approval`，已真实生效）和工具权限（`tool-system::permission`）是两套模型，求值顺序各写一份，结论可能互相矛盾。

## 决策

1. 按 Q2=A，工具权限并入 `runtime::approval`：新增 `runtime::approval::decide::decide`，作为唯一的决策函数。
2. 两类规则共用一张求值顺序表 `EVALUATION_ORDER`：

| 顺序 | 阶段            | 来源                                   |
| ---- | --------------- | -------------------------------------- |
| 1    | Hardcoded       | 不可覆盖的硬规则（如需要管理员权限）   |
| 2    | PathRule        | 调用涉及的每个路径；取最严格的结论     |
| 3    | SessionOverride | 会话临时允许 / 拒绝                    |
| 4    | ToolRule        | 工具页的逐工具规则                     |
| 5    | Annotation      | 注解推导（破坏性 → ask，只读 → allow） |
| 6    | Mode            | 全局策略模式                           |
| —    | Default         | 各阶段都没有意见时允许                 |

3. 第一个有意见的阶段做出决定。路径阶段的 `allow` 只表示“没有异议”，不做决定，因此路径放行不会越过后面的工具规则；会话或工具层的放行也无法解除路径拒绝。
4. `path_verdicts`（审批卡）和 `ToolPermissionManager::check`（ToolGateway）都只把事实填进 `DecisionInput`，再调用 `decide`。审批卡沿用 ADR-0012 的 `effective_decision`，叠加审批模式的调整。
5. `minds-tool-system` 新增对 `minds-runtime` 的依赖，二者都是纯 Rust，不依赖 tauri，符合规则 5。

## 后果

- 求值顺序只在一处定义，有单测固定。
- 工具权限的旧顺序里“会话覆盖”排在“硬规则”之后，现在统一放在“路径规则”之后，会话放行无法再越过路径拒绝。
- 两套 `PolicyMode` 仍是两个类型（工具侧多一个 `Smart`）；合并它们涉及设置迁移，另行处理。

## 备选

- Q2=B：路径审批并入 tool-system。路径审批是已生效的一方，倒过来迁移风险更大，否决。
