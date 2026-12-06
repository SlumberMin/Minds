# Codex CLI 机制分析

> 对象：本机安装的 OpenAI Codex CLI **0.174.0**（`codex-cli`），用户目录 `~/.codex`。
>
> 证据等级：**【本机】** = 直接读取 `~/.codex` 配置或运行 `codex <sub> --help` / `codex app-server generate-json-schema` 得到的协议定义；【推断】= 基于 schema 的语义推断。
> 只读分析；未发送任何模型请求，凭据已脱敏。

## 1. 最大的发现：app-server 是给 GUI 的官方协议

`codex app-server generate-json-schema --out <dir>` 能直接导出**完整的、带 JSON Schema 的协议定义**。本次导出结果：

| 项                                | 数量                                                                                   |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| 顶层 schema 文件                  | 39                                                                                     |
| `v2/` 下的消息类型                | **293**                                                                                |
| `v2/` 下的请求方法（`*Params`）   | **100**                                                                                |
| `v2/` 下的通知（`*Notification`） | **86**                                                                                 |
| 协议格式                          | **JSON-RPC 2.0**（有 `JSONRPCMessage`、`RequestId`、`ClientRequest`、`ServerRequest`） |

这与 OMP 的私有 NDJSON 协议形成鲜明对比：**Codex 把"被其他程序驱动"当成一等公民**，还提供 TypeScript 绑定生成（`generate-ts`）。

### 1.1 协议覆盖面（按方法名）

| 域             | 方法                                                                                                                                                                                                                                                                             |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 会话（Thread） | `ThreadStart` `ThreadList` `ThreadRead` `ThreadResume` `ThreadFork` `ThreadArchive` `ThreadDelete` `ThreadUnarchive` `ThreadSetName` `ThreadMetadataUpdate` `ThreadItemsList` `ThreadTurnsList` `ThreadLoadedList` `ThreadSectionCreate/Delete/List/Move/Update`（**会话分组**） |
| 回合           | `TurnStart` `TurnSteer` `TurnInterrupt`                                                                                                                                                                                                                                          |
| 上下文         | `ThreadCompactStart`（显式压缩）、`ThreadRevert`（**回退**）、`ThreadInjectItems`                                                                                                                                                                                                |
| 目标           | `ThreadGoalSet` `ThreadGoalGet` `ThreadGoalClear`                                                                                                                                                                                                                                |
| 命令执行       | `CommandExec` `CommandExecWrite` `CommandExecResize` `CommandExecTerminate` `ThreadShellCommand`                                                                                                                                                                                 |
| 文件系统       | `FsReadFile` `FsWriteFile` `FsReadDirectory` `FsCopy` `FsRemove` `FsCreateDirectory` `FsGetMetadata` `FsWatch` `FsUnwatch`                                                                                                                                                       |
| 配置           | `ConfigRead` `ConfigValueWrite` `ConfigBatchWrite` `ConfigRequirementsRead` `ExperimentalFeatureList/Set`                                                                                                                                                                        |
| 模型           | `ModelList` `ModelProviderList` `ModelProviderConfigWrite` `ModelProviderDefaultSet` `ModelProviderCapabilitiesRead`                                                                                                                                                             |
| 权限           | `PermissionProfileList` `ThreadApproveGuardianDeniedAction`                                                                                                                                                                                                                      |
| MCP            | `ListMcpServerStatus` `McpResourceRead` `McpServerToolCall` `McpServerOauthLogin` `McpServerElicitationRequest`                                                                                                                                                                  |
| 技能           | `SkillsList` `SkillsConfigWrite` `SkillsExtraRootsSet` `PluginSkillRead`                                                                                                                                                                                                         |
| 插件           | `PluginList` `PluginInstall` `PluginUninstall` `PluginRead` `PluginReconcile` `PluginInstalled` `PluginShare*`                                                                                                                                                                   |
| 市场           | `MarketplaceAdd` `MarketplaceRemove` `MarketplaceUpgrade`                                                                                                                                                                                                                        |
| 账户           | `GetAccount` `LoginAccount` `CancelLoginAccount` `GetAccountRateLimits` `GetAccountTokenUsage`                                                                                                                                                                                   |
| 实验           | `ExternalAgentConfigDetect` `ExternalAgentConfigImport`（**从其他 Agent 导入配置**）                                                                                                                                                                                             |

### 1.2 审批是以结构化对象发送的

`CommandExecutionRequestApprovalParams` 的 schema 里直接包含：

```
AdditionalFileSystemPermissions
  ├─ entries[]            FileSystemSandboxEntry
  ├─ read[]               （deprecated，将被 entries 取代）
  ├─ write[]              （deprecated）
  └─ globScanMaxDepth
AdditionalNetworkPermissions
```

即：**审批请求本身携带"这次要读哪些路径、写哪些路径、访问哪些网络"的清单**，而不是一段标题文本。UI 可以直接渲染成"本次请求将写入 3 个文件"，用户的选择再结构化地回传。

> 这与 OMP 的 `select` + `Allow tool: <name>` 文本契约是两种代际的做法。Minds 的 OMP 适配器必须处理后者（见 [风险 R2](../05-tech-debt-and-risks.md#r2)），但**领域模型应按 Codex 这种结构化审批来设计** —— 这样以后接入 Codex 这类 Runtime 时，UI 无需改动。

## 2. 会话模型【本机 schema + 推断】

- **Thread** 是最外层容器，支持 `Section`（分组）、`Archive`、`Fork`、`Revert`。
- `ThreadRevert` 说明**回退是协议能力**，不是 UI 模拟。
- `ThreadCompactStart` 说明压缩可由宿主显式触发。
- `ThreadGoalSet/Get/Clear` 说明 goal 是会话的一等属性。
- `ThreadInjectItems` 让宿主向会话注入条目 —— 这是"外部信息进入模型上下文"的官方入口，比让宿主伪造消息更干净。

## 3. 配置模型【本机】

`~/.codex/config.toml` 的关键结构（脱敏）：

```toml
model_provider = "custom"
model = "..."
model_reasoning_effort = "max"
approvals_reviewer = "user"

[model_providers.custom]
name = "..."
base_url = "..."
wire_api = "responses"
requires_openai_auth = false

[plugins."browser-use@openai-bundled"]
enabled = true
# …十余个插件，按 `<name>@<source>` 键控

[windows]
sandbox = "unelevated"

[mcp_servers.node_repl]
args = []
```

可吸收的点：

1. **插件按 `name@source` 键控**：来源（bundled / official / 用户市场）写进键里，避免同名冲突。
2. **`approvals_reviewer = "user"`**：审批的"评审者"是可配置的实体（人 / 守护者 / 自动），而不是一个布尔开关。
3. **`[windows] sandbox = "unelevated"`**：沙箱按平台分段配置，不是全局一个开关。
4. **`mcp_servers.node_repl` 存在** —— 与 ZCode 的 `node-repl-host` 撞名，说明**"共享 JS 执行宿主"正在成为跨产品的标准组件**（见 [zcode.md](zcode.md) §4）。

## 4. 其他子命令透露的产品结构【本机】

| 子命令                                   | 说明                                                 |
| ---------------------------------------- | ---------------------------------------------------- |
| `codex agents`                           | "agent command center to browse and switch sessions" |
| `codex review`                           | 非交互代码评审                                       |
| `codex apply`                            | 把 Codex 产出的 diff `git apply` 到工作区            |
| `codex queue`                            | 给已存在的会话排队消息                               |
| `codex resume` / `fork`                  | 恢复 / 分叉会话（都支持 `--last`）                   |
| `codex archive` / `delete` / `unarchive` | 会话生命周期                                         |
| `codex migrate-rollouts`                 | 旧会话格式迁移（"paginated thread history"）         |
| `codex cloud`                            | 云端任务（实验）                                     |
| `codex doctor`                           | 诊断安装、配置、认证、运行时                         |

**`codex doctor` 值得抄**：一个自检命令覆盖安装、配置、认证、运行时四件事。Minds 也应该有一个"诊断"页/命令，输出可复制的问题报告。

## 5. 对 Minds 的启示

| #   | 启示                                                             | 落点                                                                   |
| --- | ---------------------------------------------------------------- | ---------------------------------------------------------------------- |
| 1   | **领域审批模型用结构化清单**（读/写路径、网络），而非标题文本    | `packages/runtime-contract` 的 `Approval` 类型（Phase 1 就该定对）     |
| 2   | 会话能力应包含 `list` / `fork` / `revert` / `compact` / `inject` | Runtime Adapter 的能力位；OMP 缺 list 与 revert，需自行补（见风险 R1） |
| 3   | 提供"协议自检 + 诊断"                                            | `crates/runtime` 的健康检查；UI 诊断页                                 |
| 4   | 插件键用 `name@source`，来源进键                                 | 插件注册表设计（Phase 4）                                              |
| 5   | `approvals_reviewer` 是可配置实体                                | 权限页（Phase 4）比"开关 yolo"更细                                     |
| 6   | 沙箱按平台分段配置                                               | `crates` 配置模型                                                      |
| 7   | 共享 JS 执行宿主（`node_repl`）                                  | 与 ZCode 一致，纳入工具宿主设计（Phase 3）                             |

## 6. 与 OMP 的对比小结

| 维度      | OMP RPC                     | Codex app-server                         |
| --------- | --------------------------- | ---------------------------------------- |
| 协议      | 私有 NDJSON，107 种帧       | **JSON-RPC 2.0**，100 个方法 + 86 个通知 |
| Schema    | 有 wire schema（`gen:rpc`） | **可直接导出 JSON Schema + TS 绑定**     |
| 会话列表  | **无**                      | `ThreadList`                             |
| 回退      | 无                          | `ThreadRevert`                           |
| 审批      | `select` + 标题文本         | **结构化权限清单**                       |
| 文件系统  | 无（靠工具）                | `Fs*` 全套方法                           |
| 插件/市场 | 有 CLI，无协议              | `Plugin*` / `Marketplace*`               |
| 配置读写  | 无（靠 `omp config` CLI）   | `ConfigRead` / `ConfigValueWrite`        |

> 结论：**Codex 的协议面更宽，OMP 的工具与运行时更深**。Minds 的适配器抽象要能吃下两种风格 —— 这也从反面验证了"UI 只认领域模型"的正确性。
