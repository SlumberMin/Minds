# ADR-0017：单一工具装配与 ToolGateway 统一执行入口

- 状态：已采纳
- 日期：2026-12-11
- 依据：[intelligence-layer-audit.md](../../architecture/intelligence-layer-audit.md) §2、§3、§6、§8；[intelligence-layer-architecture.md](../../architecture/intelligence-layer-architecture.md) §2 S1–S7、§4.11

## 背景

审计发现：工具页和 OMP HostTool 各装配一套 registry 与权限，状态不共享；手动执行不检查权限、没有超时；HostTool 路径不写审计；`Ask` 只回一段文本；超时只写在声明里；`sandbox.rs` 名不副实；P9/P10 模块在 crate 外没有调用方。

## 决策

1. **只装配一次**（S1）：`MtsState` 持有唯一的 `ToolGateway`，host-tools 与 runtime-omp 通过 `SharedGateway` 注入这个实例。
2. **唯一执行入口**（S2）：手动执行与 HostTool 都调用 `ToolGateway::invoke`，依次做 schema 校验、权限判定、执行（带超时）。被拒绝的调用不会到达执行器，返回 `permission_denied` 错误结果。
3. **统一审计**（S3）：审计由 `invoke` 写一次，两种来源都覆盖；src-tauri 不再重复记录。会话 id 取适配器绑定的真实 id；OMP 的 `HostToolContext` 只带 tool call id，所以在 warm 进程绑定会话之前降级为 `omp-unbound:<call id>`。
4. **Ask 进入宿主审批**（S4）：Agent 调用遇到 `Ask` 时，通过 `ToolApprover` 把审批卡注入会话事件流（`SessionManager::inject`），答复先经过 ADR-0012 的宿主审查，再唤醒等待中的调用，不转发给 runtime。HostTool 回调是同步的，无法挂起，所以阻塞等待，最长 120 s，超时按拒绝处理。手动调用遇到 `Ask` 直接拒绝。`check` 会把路径类参数纳入判定。
5. **真超时**（S5）：脚本子进程到期后 kill 并回收，stdout 与 stderr 按 `max_output_bytes` 截断。Native 函数在线程中执行，到期返回 `TimedOut` 并置位取消令牌。Rust 线程无法强杀，超时的函数会脱离继续运行，它迟到的结果被丢弃。
6. **名实一致**（S6）：`sandbox.rs` 的类型改名为 `ManifestLimits*`，文档写明不提供任何进程隔离；保留 `SandboxConfig`、`SandboxExecutor` 作为类型别名。
7. **零调用模块隔离**（S7）：`version`、`trace`、`pipeline`、`testing`、`health` 放在 cargo feature 后面，默认关闭。`health` 在探针协议重做之前禁止接线。工具页的安全、健康两页注明“基于声明的静态评估，不代表运行时防护”。

## 后果

- 工具页改的权限规则，就是下一次 HostTool 调用的判定依据。审计覆盖手动和 OMP 两条路径。
- 等待审批期间，同步回调线程最长阻塞 120 s。长任务改为“句柄 + 后台任务”模式留给 ADR-0027。
- 默认构建不再编译 P9/P10 模块，它们的单测要用 `--all-features` 运行。

## 备选

- 保留两套装配，只同步规则：状态复制容易漂移，否决。
- 用 Job Object 实现真实沙箱：成本高，可以以后在 `ManifestLimits` 之外另立模块，本次不做。
