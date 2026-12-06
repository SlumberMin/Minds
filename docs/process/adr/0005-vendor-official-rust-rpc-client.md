# ADR-0005 Vendoring OMP 官方 Rust RPC 客户端

- **状态**：提议（Phase 1 执行）
- **日期**：2026-12-06

## 背景

OMP 在 `sdk/rust/omp-rpc` 提供官方 Rust 客户端，但 `version = 0.1.0`、`publish = false`，没有发布到 crates.io。两个参考项目都各自手写了 TS 传输层（NDJSON 解析、v2 分片重组、协议协商）。

## 决策（提议）

1. 以 **git 依赖锁定 commit** 或**原样复制**的方式引入官方客户端，放在 `crates/vendor/omp-rpc`，**不修改其中任何一行**。
2. 客户端版本与 Runtime 版本**成对锁定**，升级是一个显式动作。
3. 跟随上游 `bun run gen:rpc` 重新生成 `wire.rs`，不手改生成代码。
4. 阻塞式客户端每个会话独占一个线程，经 channel 桥接 Tauri 的 async 运行时。
5. 不再在 TS 侧保留任何 OMP wire 类型；前端只认 Minds 领域类型。

## 依据

- 官方客户端已覆盖 v2 协商、分片校验、按 id 关联、`prompt_and_wait`、宿主工具 / URI、进程组拆除，且只依赖 serde。
- omp GUI 的 `rpc-bridge.ts` 与其在职责上完全重合，重复实现没有收益。

## 后果

- 正面：省掉一整块易错的传输层代码；协议正确性由上游负责。
- 代价：上游不发版，需要自己跟进；API 尚年轻，可能遇到需要向上游提 patch 的地方。

## 备选方案

- 用 Rust 重写 omp GUI 的 `rpc-bridge.ts`：可控，但重复造轮子，且分片校验这类代码一旦出错后果隐蔽。不采用。

## 执行注意

git 依赖会把整个 OMP 仓库拉进Cargo 的依赖图（仓库很大），**倾向原样复制**并记录来源 commit 与许可证。
