# 24 — 桌面工具架构研究：OpenHands / Windows MCP Server / desk-mcp

> READ-ONLY 研究。对比三个开源项目的工具（tool）架构，提取对 Minds 有价值的设计模式。

## 1. 项目概览

| 项目                   | 语言                      | 定位                                            | 工具数                               |
| ---------------------- | ------------------------- | ----------------------------------------------- | ------------------------------------ |
| **OpenHands**          | TypeScript + Python       | 多 Agent 控制前端（Agent Canvas）+ 后端 SDK     | 工具定义在 `software-agent-sdk` 仓库 |
| **Windows MCP Server** | Go                        | MCP stdio server，桥接 AI Agent 与 Windows 桌面 | ~35 工具                             |
| **desk-mcp**           | Node.js + PowerShell + C# | MCP stdio server，桌面自动化                    | ~46 工具                             |

### 1.1 OpenHands 架构演进

OpenHands 已从最初的 Python agent runtime 演化为多仓库架构：

| 仓库                           | 职责                                                             |
| ------------------------------ | ---------------------------------------------------------------- |
| `OpenHands/OpenHands`          | Agent Canvas UI（React/TypeScript），前端状态、后端选择          |
| `OpenHands/software-agent-sdk` | Python SDK、Agent Server、agents/tools、事件、REST/WebSocket API |
| `OpenHands/extensions`         | 可复用公共技能、插件、集成                                       |
| `OpenHands/automation`         | 自动化定义、调度、webhook、运行历史                              |

当前仓库的 `src/` 是 React 前端，工具定义在 SDK 仓库。核心设计方向是 **Agent Canvas**——一个控制多个 agent 后端的统一界面，支持 ACP（Agent Client Protocol）。

### 1.2 Windows MCP Server 定位

Go 编写的 MCP stdio server，是 Python 版 Windows-MCP 的移植。依赖链：

- `deploymenttheory/go-bindings-win32` / `go-bindings-wmi` — Win32/WMI 绑定
- `deploymenttheory/mcp-server-core` — 平台无关的 inventory engine、toolkit、MCP surface
- `deploymenttheory/agentweave-harness` — 安全栈（guardrails）
- `modelcontextprotocol/go-sdk` — 官方 MCP Go SDK

感知层是 UI Automation 无障碍树，**不使用 CV 模型**。

### 1.3 desk-mcp 定位

Node.js MCP server + PowerShell worker 进程 + C# UIA 原生代码。通过 `@modelcontextprotocol/sdk` 实现 MCP 协议。特色是单长运行 PowerShell worker 避免每次调用 ~1.5s 启动成本。

---

## 2. 工具定义与注册

### 2.1 Windows MCP Server：`NewToolFromHandler` 模式

每个工具是一个返回 `inventory.ServerTool` 的函数，放在 `pkg/windows/` 下按主题分文件：

```go
func Clipboard() inventory.ServerTool {
    return NewToolFromHandler(
        ToolsetSystem,                    // 1. toolset 归属
        mcp.Tool{
            Name: "Clipboard",
            Description: "...",
            Annotations: &mcp.ToolAnnotations{
                Title: "Clipboard get/set",
                ReadOnlyHint: false,
            },
            InputSchema: &jsonschema.Schema{Type: "object", ...},
        },
        func(ctx context.Context, deps ToolDependencies,
             req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
            args, err := ArgsMap(req)           // 统一参数解析
            text, err := deps.Desktop().ClipboardGet()  // 通过 deps 访问引擎
            return NewToolResultText(text), nil  // 结果构造器，Go error = nil
        },
    )
}
```

**关键设计决策：**

1. **Annotations 是 load-bearing metadata**——`ReadOnlyHint`、`DestructiveHint`、`OpenWorldHint` 直接决定策略引擎如何裁决。`TestEveryWriteToolIsAnnotatedDestructive` 使未标注的写入工具默认被拒绝。
2. **参数解析走 toolkit 辅助函数**（`OptionalIntSlice`、`OptionalBool` 等），不手写。因为 Claude Desktop 会剥离 `anyOf` 并将 bool/array 字符串化。
3. **`IsError` 约定**——预期失败返回 `IsError` 结果 + nil Go error（模型可读并自修正）；非 nil Go error 仅用于基础设施故障。
4. **注册在 `AllTools()` 中集中管理**，有 deliberate tripwire 测试 `TestExpectedToolCount` 防止漏注册。

### 2.2 desk-mcp：`reg()` 注册辅助

```javascript
function reg(name, def) {
	const schema = def.schema || {};
	const handler = def.handler;
	server.registerTool(
		name,
		{
			title: def.title || name,
			description: def.description || "",
			inputSchema: zod.object(schema),
			annotations: def.annotations || {},
		},
		async (args) => {
			try {
				const result = await handler(args);
				return { content: [{ type: "text", text: JSON.stringify(result, null, 2) }] };
			} catch (e) {
				return { isError: true, content: [{ type: "text", text: String(e) }] };
			}
		},
	);
}
```

约 46 个工具通过 `reg()` 注册。每个工具定义包含：

- Zod schema 参数定义 + `.describe()` 给 LLM 的指引
- 可选的 `annotations`（`readOnlyHint`、`destructiveHint`）
- handler 函数

**工具禁用机制：** `DESK_DISABLE_TOOLS` 环境变量支持 glob 模式禁用工具。

### 2.3 OpenHands：多仓库分离

工具定义在 `software-agent-sdk` 仓库的 `agents/tools/` 中。前端 Canvas 通过 REST/WebSocket API 消费 agent server 的工具能力。工具定义与 UI 完全解耦。

---

## 3. 执行架构

### 3.1 Windows MCP Server：STA 线程模型

**核心约束：** 整个 `internal/desktop` 拥有**一个** COM 公寓线程化（STA）OS 线程。

```
com.go:181-234 → 锁定线程，永不解锁
  → SetProcessDpiAwarenessContext(per-monitor-v2)
  → CoInitializeEx(APARTMENTTHREADED)
  → CoInitializeSecurity(RPC_C_IMP_LEVEL_IMPERSONATE)
```

所有 COM/UIA/合成输入/剪贴板/窗口操作通过 `Desktop.Do()` 完全序列化。`safeCall` 恢复 panic，单次坏调用不能杀死线程。

**规则：**

- `Do` 绝不在 `internal/desktop` 外部调用
- UIA 元素生命周期绑定线程：retained 元素 `AddRef`，在同一线程释放
- WMI 是 MTA，有独立 worker 线程
- 屏幕捕获故意不走 `Do`（线程无关），允许录制 goroutine 并发捕获帧

**中间件链（接收路径，由外到内）：**

```
inject-deps → cache-hits → audit → telemetry → rug-pull → tool-policy
```

策略引擎是最内层，不可绕过。

### 3.2 desk-mcp：PowerShell Worker 模式

```
Node.js MCP Server (server.mjs)
    ↕ base64 编码行 over stdio
PowerShell Worker (worker.ps1) — 单长运行进程
    ↕ Add-Type 编译 C# 代码
C# UIA Native (uia-native.cs) — STA 线程
```

**关键设计：**

1. **Worker 进程复用**——避免每次工具调用 ~1.5s PowerShell 启动成本
2. **STA 线程管理**——`UiaNative.Run()` 创建专用 STA 线程，通过 `ManualResetEventSlim` 同步
3. **超时与毒化**——超时后放弃 STA 线程（`_poisoned++`），下次调用创建新线程
4. **电路断路器**——per-tool+window 冷却期（`UI_COOLDOWN_MS=90s`），挂起时杀死 worker
5. **输入桌面附加**——`AttachInputDesktop()` 确保 STA 线程连接到正确的输入桌面

**UIA 元素缓存：**

- `_elementMap` 字典 + `_elementRing` 环形缓冲
- 最大 1000 元素（`MaxCachedElements`）
- 元素 ID 格式：`el_{session}_{seq}`
- 过期元素自动淘汰

### 3.3 OpenHands：Agent Server 后端

Agent Server（Python）运行 agent + tools，通过 REST/WebSocket API 与 Canvas 前端通信。支持 Docker sandbox 执行和多种后端。

---

## 4. Windows 特定实现

### 4.1 UI Automation 实现对比

| 方面     | Windows MCP Server            | desk-mcp                                                     |
| -------- | ----------------------------- | ------------------------------------------------------------ |
| 语言     | Go + `go-bindings-win32`      | C# via `Add-Type`                                            |
| 线程模型 | 单 STA 线程 + `Desktop.Do()`  | 单 STA 线程 + `Slot`/`Pump` 模式                             |
| 树遍历   | `tree.go` — `AddRef` 保留元素 | `TreeJson()` — 递归 `BuildNodes()`                           |
| 紧凑模式 | —                             | `BuildNodesCompact()` — 位置数组代替命名对象，节省 >50% 字符 |
| 元素缓存 | snapshot 级别，线程绑定释放   | `_elementMap` 字典 + 环形缓冲，1000 元素上限                 |
| 超时处理 | 引擎级                        | 电路断路器 + worker 重启                                     |
| 表格读取 | —                             | `TableJson()` — `GridPattern` 原生访问                       |
| 选择操作 | —                             | `SelectJson()` — `ExpandCollapse` + `SelectionItem` 组合     |

**desk-mcp UIA 模式支持：**

- `InvokePattern` — 按钮点击
- `ValuePattern` — 文本设置
- `TogglePattern` — 开关切换
- `SelectionItemPattern` — 列表/标签选择
- `ExpandCollapsePattern` — 下拉展开
- `GridPattern` — 表格读取
- `TextPattern` — 文档文本提取

**Windows MCP Server 的 UIA 元素生命周期管理更严格：**

- 元素在遍历时 `AddRef`
- 在 snapshot 切换时在同一线程释放
- 绝不在调用者 goroutine 释放

### 4.2 屏幕捕获

| 项目               | 机制                                                    |
| ------------------ | ------------------------------------------------------- |
| Windows MCP Server | `captureScreen()` 创建自己的 DC，线程无关，允许并发录制 |
| desk-mcp           | PowerShell worker 调用 .NET 截屏 API                    |

### 4.3 OCR

| 项目               | 机制                                                                        |
| ------------------ | --------------------------------------------------------------------------- |
| Windows MCP Server | 不使用 OCR，纯无障碍树感知                                                  |
| desk-mcp           | `Windows.Media.Ocr`（Windows 内置），支持 4K/8K 分片，Set-of-Marks 视觉标记 |

### 4.4 浏览器集成

desk-mcp 通过 Chrome DevTools Protocol（CDP）直接访问 DOM：

- 启动 Chrome/Edge 带 `--remote-debugging-port`
- `browser_start`、`browser_list`、`browser_tree`、`browser_descendants`、`browser_click`
- 直接读取 DOM 而非通过 UIA

### 4.5 其他 Windows API

**Windows MCP Server 独有：**

- WMI 查询（独立 MTA worker）
- TPM 证明（`tpmtool`）
- Windows Credential Manager 集成
- Windows Firewall COM 接口（`HNetCfg.FWRule`）
- WinINET 代理设置
- 虚拟桌面管理

**desk-mcp 独有：**

- 虚拟桌面管理（`desktop` 工具）
- 鼠标/键盘合成输入（`SendInput`）
- 窗口位置/大小控制（`SetWindowPos`）
- 剪贴板读写

---

## 5. 安全与权限模型

### 5.1 Windows MCP Server：纵深防御

**策略引擎（Policy Engine）：**

- 位于 MCP 调用者和工具处理器之间，不可绕过
- 裁决：`allow` / `warn` / `hold`（人工审批）/ `deny` / `kill`
- 规则匹配：工具名、toolset、annotation（read-only/destructive/open-world）、scope
- 默认模式 `audit`——上限为 `warn`，不拒绝

**哈希链审计日志：**

- SHA-256 摘要参数（从不记录原始参数）
- 每次调用链入前一记录的哈希
- 篡改可检测

**Rug-pull 检测：**

- 指纹 4 个表面：tools、prompts、resources、server/discover
- 检测运行时清单变化

**Kill Switch（分层）：**

```
banner → seal audit → finalize recording → isolate → kill procs → lock → shutdown → abort
```

- 审计和密封在任何遏制之前
- 录制在关机前最终确定
- Agent 面 Kill 工具**不是**权威触发器（防止 agent DoS）

**Egress 代理：**

- 环回转发代理，仅允许白名单域名
- 白名单检查在 DNS 解析之前（拒绝不产生 DNS 查询）
- 禁止地址检查在解析后的 IP 上（防 loopback/RFC1918/169.254.169.254 绕过）
- 仅绑定 loopback

**设备姿态评估：**

- MDM 注册、Entra join、Secure Boot、BitLocker、VBS/HVCI、TPM
- 信号缓存带 TTL（`dsregcmd`、WMI、`tpmtool` 各需数百毫秒）

**凭证不变量：**

- Agent 可以*使用*秘密但永远不能*读取*
- `InjectCredential` 直接转换为击键，清零缓冲区
- 只返回粗略长度带（不返回精确长度，防猜测确认）
- `Credentials` 工具只有 `list`/`verify`/`inject` 三种模式，**不添加 `get`/`read`**

**Harness Servant 模式：**

- 外部编排进程通过命名管道控制
- `signal.evaluate` 仅使用声明的 ID
- `actuate` 执行封闭阶梯集
- 通道丢失取消运行上下文

### 5.2 desk-mcp：轻量级控制

- `DESK_DISABLE_TOOLS` 环境变量禁用工具（glob 模式）
- 无策略引擎，依赖 MCP 客户端的权限控制
- 错误处理：`R()` 包装器捕获异常，返回 `{isError: true}`

### 5.3 OpenHands：前端权限

- 前端通过 Agent Server API 访问工具
- 权限控制在 Agent Server 后端
- 支持多种后端（本地、云、托管）

---

## 6. Toolset 与 Persona 概念

### 6.1 Windows MCP Server

**13 个 Toolset：**

| Toolset     | 默认 | 工具                                                                            |
| ----------- | ---- | ------------------------------------------------------------------------------- |
| screen      | ✓    | CaptureScreen, ListMonitors                                                     |
| interaction | ✓    | ClickAt, TypeText, PressKey, ScrollAt, MouseMoveTo, DragTo                      |
| apps        | ✓    | LaunchApp, ListWindows, FocusWindow, CloseWindow, WindowInfo, SetWindowPosition |
| system      | ✓    | Clipboard, SystemInfo, ListProcesses, TerminateProcess                          |
| shell       |      | RunShell                                                                        |
| filesystem  |      | ReadFile, WriteFile, ListDirectory                                              |
| web         |      | OpenUrl, HttpRequest                                                            |
| diagnostics |      | HealthProbe, SystemProbe, GuardrailStatus                                       |
| testing     |      | ConformanceCheck                                                                |
| planning    |      | Planner                                                                         |
| packages    |      | InstallPackage                                                                  |
| credentials |      | Credentials                                                                     |

**选择旋钮（按顺序应用）：**

1. `--persona` — 预设组合
2. `--toolsets` — 显式启用
3. `--tools` — 显式启用
4. `--exclude-tools` — 显式禁用（总是赢）
5. `--read-only` — 钝器

**3 个内置 Persona：**

- `first-line-support` — 只读诊断
- `qa-test-engineer` — 测试自动化
- `business-user` — 日常办公

Persona 是编译时预设，**不支持自定义**。

### 6.2 desk-mcp

无 toolset/persona 概念。所有工具平铺注册，通过 `DESK_DISABLE_TOOLS` 控制可见性。

---

## 7. 批量执行

### 7.1 desk-mcp 的 Batch 工具

```javascript
batch({
	steps: [
		{ tool: "focus", args: { title: "Notepad" } },
		{ tool: "type", args: { text: "Hello ${steps.0.element.name}" } },
	],
});
```

- 服务端顺序执行
- 步骤引用：`${steps.N.field.subfield}`
- 每步 schema 验证
- 预算截止时间

### 7.2 Windows MCP Server

无批量工具。每个工具独立调用，通过策略引擎裁决。

---

## 8. 对 Minds 的启示

### 8.1 高价值模式

| 模式                                     | 来源        | 价值                                                           |
| ---------------------------------------- | ----------- | -------------------------------------------------------------- |
| **Annotations 是 load-bearing metadata** | Windows MCP | `ReadOnlyHint`/`DestructiveHint` 直接驱动权限决策，不是文档    |
| **中间件链**                             | Windows MCP | 接收路径：inject-deps → audit → policy，策略引擎最内层不可绕过 |
| **STA 线程单例**                         | 两者        | UIA/COM 必须单线程序列化，超时毒化+重建                        |
| **Worker 进程复用**                      | desk-mcp    | 避免每次调用启动成本，通过 stdio 行协议通信                    |
| **电路断路器**                           | desk-mcp    | per-tool+window 冷却期，防止挂起 UIA 拖垮整个系统              |
| **`IsError` 约定**                       | Windows MCP | 预期失败返回 `IsError` + nil error，模型可读并自修正           |
| **凭证不可读**                           | Windows MCP | Agent 可使用但不可读取秘密，击键注入，零缓冲区                 |
| **哈希链审计**                           | Windows MCP | SHA-256 参数摘要，篡改可检测                                   |
| **紧凑树格式**                           | desk-mcp    | 位置数组代替命名对象，节省 >50% token                          |
| **元素缓存 + 环形缓冲**                  | desk-mcp    | 避免重复遍历，1000 元素上限，自动淘汰                          |

### 8.2 架构建议

**工具定义层：**

```rust
// crates/runtime-omp/src/tool.rs
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub toolset: ToolsetId,
    pub annotations: ToolAnnotations,  // load-bearing
    pub input_schema: JsonSchema,
}

pub struct ToolAnnotations {
    pub read_only: bool,       // 驱动策略
    pub destructive: bool,     // 驱动策略
    pub open_world: bool,      // 驱动策略
}
```

**执行层：**

```rust
// crates/runtime-omp/src/executor.rs
pub trait ToolExecutor: Send + Sync {
    fn execute(&self, ctx: ToolContext, req: ToolRequest) -> ToolResult;
}

// 中间件链
pub type Middleware = fn(Request, Next) -> Response;
// inject-deps → audit → policy → handler
```

**Windows 桌面层：**

```rust
// crates/desktop/src/uia.rs
// 单 STA 线程 + Do() 序列化
// 超时 → 毒化 → 重建线程
// 元素缓存 + 环形缓冲
```

### 8.3 安全层建议

Minds 作为桌面工作台，需要比 desk-mcp 更强的安全模型：

1. **策略引擎**——工具调用路径上不可绕过的裁决点
2. **审计日志**——所有工具调用，参数摘要（非原始值）
3. **Toolset 分组**——按风险级别分组，默认只启用核心组
4. **Persona 预设**——不同场景（开发、测试、办公）不同工具集
5. **凭证隔离**——Windows Credential Manager 集成，使用但不读取

### 8.4 不直接采用的

| 模式             | 原因                           |
| ---------------- | ------------------------------ |
| Kill Switch 分层 | Minds 不是高安全场景，过度设计 |
| Egress 代理      | Tauri 应用有自己的网络层       |
| Harness Servant  | 单用户桌面不需要外部编排       |
| 设备姿态评估     | 企业合规场景才需要             |

---

## 9. 参考链接

- OpenHands: https://github.com/All-Hands-AI/OpenHands
- OpenHands SDK: https://github.com/OpenHands/software-agent-sdk
- Windows MCP Server: https://github.com/deploymenttheory/windows-mcp-server
- Windows MCP Server Security: `docs/security-architecture.md`
- Windows MCP Server Toolsets: `docs/toolsets-and-personas.md`
- desk-mcp: https://github.com/DigitalDog1/desk-mcp
- desk-mcp UIA Native: `uia-native.cs`
- desk-mcp Worker: `worker.ps1`
