# ADR-0001 以官方 RPC 集成 OMP，不打补丁

- **状态**：已采纳
- **日期**：2026-12-06

## 背景

Minds 以 Oh My Pi（OMP）为底层 Runtime，需要选择接入方式。两个参考项目给出了三种先例：omp GUI 用官方 `omp --mode rpc-ui`；OMP Studio 锁定上游 v19.2.1 并施加 overlay + 4 个 seam 补丁，产出私有的 `omp --mode studio-host`；两者都有直接读取 OMP 私有文件的代码。

## 决策

1. 只通过 OMP 官方支持的接口与之通信：**`omp --mode rpc-ui` RPC**，辅以 `omp config` 等 CLI 子命令。
2. **不修改、不 patch OMP 源码，不维护 fork。**
3. 尊重 OMP 的全部状态：配置、会话、工具生态、审批语义。需要写入 OMP 文件时采用合并式写入并保留未知字段。
4. 官方接口覆盖不了的需求：先评估产品取舍 → 再向上游贡献 → 不以 patch 作为常规手段。

## 依据

- 项目最高原则即"不要重新实现 OMP 已提供的 Agent Runtime"。
- OMP 的 RPC 是面向程序化宿主设计的正式协议：版本协商、无损分片、`prompt_result` 与 `session_settled` 语义、宿主自键控的 `open_session`、宿主工具、子代理订阅，并有 Go / Python / Rust / TS 四种官方客户端。
- patch 路线的维护成本有实证：OMP Studio 的 `docs/migrations/` 有 18 份升级迁移报告，且始终落后上游数个版本。

## 后果

- 正面：升级 OMP 是"替换二进制 + 跑契约测试"，而不是重新套补丁；与终端 omp 完全互操作。
- 代价：受官方接口能力边界约束 —— 没有会话列表 API（风险 R1）、审批是文本契约（风险 R2）。这些在适配器内隔离并加测试。

## 备选方案

- **打补丁 / 私有 fork**（OMP Studio 路线）：能力最大，但每次上游发版都要重做，违背项目原则。仅当某个必须功能长期无法通过官方接口实现、且上游不接受贡献时，才重新评估。
- **进程内 SDK**：要求宿主是 Bun 进程，与 Tauri 架构冲突。
- **ACP**：面向编辑器，能力面窄。
