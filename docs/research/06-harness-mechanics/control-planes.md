# 控制平面：T3 Code · ORCA · PASEO

> 这三个是**本轮最接近 Minds 目标形态**的项目：都是"桌面 + 手机 + 远程，统一控制多个 coding agent"。
>
> | 项目        | Stars      | 定位                                                   |
> | ----------- | ---------- | ------------------------------------------------------ |
> | **T3 Code** | **90.9k**  | "coding agents 的**开源控制平面**"                     |
> | **ORCA**    | **159.8k** | "用你自己的订阅跑一支 **Bot 舰队**"                    |
> | **PASEO**   | 27.3k      | "desktop / mobile / web / CLI 的 **agentic 开发环境**" |
>
> 证据等级：【本机】已克隆读 README 与 docs；【公开】官方站点。三个都是 MIT。

---

## 一、T3 Code：控制平面（Control Plane）

> `pingdotgg/t3code` · MIT · 90.9k stars · 【本机】

### 1.1 一句话定位

> "The open-source **control plane** for coding agents."

> "T3 Code runs the coding agents on **your machine** and gives them **one fast interface**. Start a thread at your desk, then **approve the next step from your phone**."

这句话把产品讲透了：**Agent 跑在你机器上，界面是统一的，任务可以从手机接管。**

### 1.2 支持的 Agent（关键）

> "It works with Claude Code, Codex, OpenCode, Grok Build, Antigravity, Kiro, **Pi**, Muse Code, fx, and **any ACP agent**."

注意 **Pi**（OMP 的上游）和 **任何 ACP agent** —— 它的接入面完全靠 **ACP 协议**，不是为每家写适配。

### 1.3 六个卖点（原文）

| 卖点                         | 含义                                                        |
| ---------------------------- | ----------------------------------------------------------- |
| **Your subscriptions**       | 不转售 token，驱动你已登录的 Agent                          |
| **Every agent in one place** | 中途换模型；让 Claude 把任务交给 Codex                      |
| **Desktop, web, and phone**  | 一个 server，所有客户端看到同样的 threads                   |
| **Remote ready**             | 任意机器跑 Agent；LAN / Tailscale / T3 Connect              |
| **Git built in**             | 每个 thread 独立 worktree；review diff → commit → push → PR |
| **Fast**                     | "We measure it, and we treat **a dropped frame as a bug**"  |
| **Open**                     | MIT，可 fork（但商标受限）                                  |

### 1.4 架构（`apps/` 六个应用）

```
apps/
├── server/      ← 核心：t3 CLI + 服务端
├── desktop/     ← Electron 44
├── mobile/      ← Expo 58（iOS + Android 原生）
├── mobile-nitro/
├── web/         ← 浏览器客户端
├── docs/
└── marketing/
```

**这是"一个 server，多端客户端"的完整实现**：desktop / mobile / web 共享同一个 server，所以"所有客户端看到同样的 threads"。

技术栈：**Electron 44 + Effect + Tailwind 4**（`effect` 在 catalog 里，说明是核心依赖）。

### 1.5 ACP 接入：最详细的实现（`docs/user/providers-acp.md`）

这一节是**整份调研里对 ACP 讲得最清楚的材料**：

| 能力           | 实现                                                                                          |
| -------------- | --------------------------------------------------------------------------------------------- |
| **来源**       | 官方 [ACP Registry](https://agentclientprotocol.com/get-started/registry) 或本地任意 ACP 命令 |
| **版本协商**   | "negotiates **ACP v2 preview** when supported and **falls back to ACP v1** automatically"     |
| **安装路径**   | `<t3-home>/tools/<agent-id>/<version>/`，**SHA-256 校验**                                     |
| **更新**       | 后台检查 Registry 更新，下次 provider 刷新时安装                                              |
| **本地覆盖**   | Executable override 用自己的二进制                                                            |
| **登录**       | Browser sign-in / Terminal sign-in / API keys                                                 |
| **凭据**       | 留在 Agent 自己的存储里，T3 不接管                                                            |
| **模型**       | Agent 自动上报；可加 Custom models                                                            |
| **命令与技能** | `/` 显示 Agent 斜杠命令；`$` 显示 skill 菜单                                                  |
| **原生命令**   | `List sessions` 把已有会话导入为 T3 threads                                                   |

### 1.6 权限模式：四档（`docs/user/permission-modes.md`）

| 模式                  | 行为                                     |
| --------------------- | ---------------------------------------- |
| **Supervised**        | 审批请求显示在聊天里                     |
| **Auto-accept edits** | 自动批准 thread 文件夹内的编辑，其余仍问 |
| **Auto**              | 自动批准                                 |
| **Full access**       | 完全放行                                 |

**关键判断**：T3 把"路径范围"作为自动批准的条件（Auto-accept edits 只批"thread 的文件夹内"）。这比"全有或全无"精确，而且与 OMP 的 `always-ask-cached`（按目标路径授权）同源。

### 1.7 后台服务与远程访问

```sh
t3 up                  # 让其他设备能访问
t3 status              # 查看如何被访问
t3 service install     # 安装并启动
t3 pair                # 配对设备
t3 up --lan            # 监听 LAN / Tailscale
```

安全细节（值得抄）：

- **"New services bind to localhost only"** —— 默认只监听回环；
- 开 LAN 需要显式 `--lan`，并提示"anyone on that network can reach the port (**gated by pairing**)"；
- **"Pairing codes are never written to logs"** —— 配对码不进日志；
- `T3CODE_HOST` / `T3CODE_LAN` 环境变量控制。

> 这与 [07 的 C8](07-mechanisms-to-adopt.md)（本地接口默认鉴权）完全一致，而且给出了**配对码**这个具体机制。

### 1.8 对 Minds 的直接启示

| 结论                                                              | 落点                                                   | 优先级 |
| ----------------------------------------------------------------- | ------------------------------------------------------ | ------ |
| **"一个 server，多端客户端"** 是正确的会话架构                    | 与 Minds 的 Rust 侧会话槽位一致；多窗口/远程是自然延伸 | **P1** |
| **ACP 是接入多种 Agent 的标准路径**（T3 支持的 Pi 就是 OMP 上游） | 若 Minds 要接 OMP 以外的 Agent，ACP 优先于自定义适配   | P1     |
| ACP 版本协商（v2 preview → v1 回退）                              | 适配器要做能力协商，不要硬编码版本                     | P1     |
| Agent 安装到 `<home>/tools/<id>/<version>/` + SHA-256             | 插件/Agent 缓存目录设计                                | P2     |
| **四档权限 + "路径范围"作为自动批准条件**                         | 权限页（Phase 4）                                      | P1     |
| 默认只监听 localhost + 配对码 + 配对码不进日志                    | 本地服务安全                                           | **P1** |
| 每个 thread 独立 worktree                                         | 工作区（Phase 3）                                      | P2     |
| "dropped frame 是 bug"                                            | 设计验收标准（已有类似要求）                           | —      |

---

## 二、ORCA：Bot 舰队

> `stablyai/orca` · MIT · **159.8k stars** · Electron · 【本机】

### 2.1 定位

> "**Bots inside your agent IDE.** Open source. **Bring your own everything**: your Claude Code or Codex, your local or remote machines, your tools. **Ask from Slack or your phone**."

核心概念是 **Bot**，不是 thread：

> "Ask a bot in **Slack, Linear, or GitHub** to fix a bug, and come back to a tested pull request. It runs on **your own Claude Code or Codex**."

### 2.2 十四个特性（README 结构）

| 特性                        | 要点                                                                                                          |
| --------------------------- | ------------------------------------------------------------------------------------------------------------- |
| **Orca Bots**               | Slack / Linear / GitHub 里提问 → 回来是已测试的 PR                                                            |
| **Chat or Terminal**        | **同一对话可在 Chat UI 与原始 CLI 间切换，不丢上下文**                                                        |
| **Orchestrate Agents**      | 一个 Agent 拆任务，启动 worker agents 在各自 workspace，回收结果                                              |
| **Run Anywhere**            | Remote Orca Server / 任意 SSH host / 每 worktree 独立云 VM；**"agents keep running when your laptop sleeps"** |
| **Mobile App**              | iOS + Android                                                                                                 |
| **Review AI Output**        | 审阅 AI 产出                                                                                                  |
| **Git Integration**         | 内置                                                                                                          |
| **Parallel Worktrees**      | 并行 worktree                                                                                                 |
| **Design Mode**             | **点选浏览器元素，复制 HTML/styles/selector 粘进 Agent 对话**                                                 |
| **GitHub & Linear, Native** | 任务列表，一键为 issue 开 workspace                                                                           |
| **Orca CLI**                | 命令行                                                                                                        |
| **Plugins**                 | 插件                                                                                                          |
| **Split Anything**          | 任意分屏                                                                                                      |
| **Desktop / Mobile**        | 三平台 + 双移动端                                                                                             |

### 2.3 三个最值得学的设计

**(1) Chat ⇄ Terminal 双向切换不丢上下文**

> "Run any agent in **Chat UI or as the raw CLI**, and **move a conversation between the two without losing context**."

这是一个非常聪明的产品判断：**GUI 与 TUI 不是替代关系，而是同一会话的两种视图**。

对 Minds 的意义：如果用户想切回 OMP 的 TUI，应该能"接着同一个会话"，而不是另开一个。

**(2) Coordinator / Worker 编排**

> "Hand a big task to one agent. It **splits the work, starts worker agents in their own workspaces**, and brings their results back."

这正是 OMP 的 `task` + worktree 隔离的产品化形态，但 ORCA 把它做成了显式角色（coordinator vs worker）。

**(3) Design Mode：把浏览器变成"取色器 + 取样式器"**

> "Click any element in Orca's browser to **copy its HTML, styles, and selector**, then paste it into your agent's chat."

这是一个极小但极实用的交互：**设计→代码的桥梁**。Minds 的浏览器面板应内置此能力。

### 2.4 技术栈

- **Electron**（`electron.vite.config.ts`）；
- 依赖很精简（**19 个 dependencies**）—— 对 160k stars 的项目来说相当克制；
- 有 `cloud/`、`mobile/`、`native/`、`opencode.json`、`orca.yaml`（配置/编排定义）。

### 2.5 对 Minds 的启示

| 结论                                                 | 落点                              | 优先级 |
| ---------------------------------------------------- | --------------------------------- | ------ |
| **Chat ⇄ Terminal 同一会话双向切换**                 | 若支持 OMP TUI 接管，必须共享会话 | P2     |
| **Coordinator / Worker 角色显式化**                  | Agent 管理（Phase 3）             | P1     |
| **Design Mode（点选元素取 HTML/styles/selector）**   | 浏览器面板（Phase 5）             | P2     |
| Bot 作为"长期存在的实体"（Slack/Linear/GitHub 入口） | 与 DS-Bot 的 long-lived bots 同源 | P2     |
| 依赖精简                                             | 工程纪律                          | —      |

---

## 三、PASEO：多端 Agentic 开发环境

> `getpaseo/paseo` · 27.3k stars · Electron · 【本机】

### 3.1 定位

> "An open source **agentic development environment** for **desktop, mobile, web, and CLI**."
>
> "Open the desktop app and work: agents, editor, terminals, diffs, pull requests, and **a browser in one window**."

### 3.2 关键能力

| 能力                       | 说明                                                                                                |
| -------------------------- | --------------------------------------------------------------------------------------------------- |
| **Parallel agents**        | 多个 Agent 同时跑，各自独立 worktree                                                                |
| **Built-in orchestration** | "Agents in Paseo can **create worktrees, launch other agents, and talk to them, across providers**" |
| **支持 Agent**             | Claude Code、Codex、Copilot、OpenCode、Pi、Antigravity、Muse Code                                   |
| **移动端**                 | "The mobile app is **the full app**, native on iOS and Android"                                     |

### 3.3 与 T3 的差异

|          | T3 Code                | PASEO                                               |
| -------- | ---------------------- | --------------------------------------------------- |
| 核心抽象 | **Thread**（控制平面） | **Agent + Worktree**（开发环境）                    |
| 远程     | T3 Connect / Tailscale | 未强调                                              |
| 移动端   | 独立 Expo app          | **"full app"**                                      |
| 编排     | 跨 Agent 移交          | **Agent 可创建 worktree、启动其他 Agent、互相通信** |

PASEO 的编排更"自组织"：**Agent 自己能启动其他 Agent 并通信**，而不只是用户手动编排。

### 3.4 对 Minds 的启示

| 结论                                                   | 说明                                           |
| ------------------------------------------------------ | ---------------------------------------------- |
| **Agent 能创建 worktree 并启动其他 Agent**             | 比"用户手动派发"更强的自动化，但需要更严的权限 |
| "移动端是完整 App"                                     | 若 Minds 做移动端，不应是"简化版"              |
| 一个窗口里集成 agents/editor/terminal/diffs/PR/browser | 与 Minds 的工作台目标一致                      |

---

## 四、三个项目的对照与共同模式

### 4.1 能力矩阵

| 能力              | T3 Code                  | ORCA                   | PASEO            |
| ----------------- | ------------------------ | ---------------------- | ---------------- |
| 多 Agent 统一界面 | ✓                        | ✓                      | ✓                |
| **ACP 接入**      | ✓（详细）                | 未强调                 | ✓（Pi 等）       |
| 移动端            | ✓                        | ✓                      | ✓                |
| 远程 / 云         | ✓（Tailscale / Connect） | ✓（SSH / 云 VM）       | —                |
| 独立 worktree     | ✓                        | ✓                      | ✓                |
| 编排              | 跨 Agent 移交            | **Coordinator/Worker** | **Agent 自组织** |
| Chat ⇄ Terminal   | —                        | **✓**                  | —                |
| Design Mode       | —                        | **✓**                  | —                |
| 权限模式          | **四档 + 路径范围**      | 未强调                 | 未强调           |
| 后台服务 + 配对   | **✓（详细）**            | —                      | —                |

### 4.2 五个共同模式

| 模式                               | 出现于                                   |
| ---------------------------------- | ---------------------------------------- |
| **一个 server，多端客户端**        | T3（六 app）、ORCA、PASEO                |
| **用你自己的订阅**（不转售 token） | T3、ORCA                                 |
| **ACP 作为接入标准**               | T3（最详细）、PASEO                      |
| **每任务独立 worktree**            | 三家                                     |
| **本地优先 + 显式远程**            | T3（localhost + 配对）、ORCA（任意机器） |

### 4.3 对 Minds 的关键结论

**这三个项目证明了 Minds 的产品方向是对的**：桌面 + 多 Agent + 本地优先 + 可控远程，是一个已经被验证的巨大市场（三家合计 **278k stars**）。

同时它们给出了 Mind**必须补齐**的具体设计：

| #   | 结论                                                  | 优先级 |
| --- | ----------------------------------------------------- | ------ |
| 1   | **会话归属 Rust server，UI 只是视图**（多端自然延伸） | **P1** |
| 2   | **ACP 是第二 Runtime 的首选接入方式**（T3 已支持 Pi） | P1     |
| 3   | **ACP 版本协商 + 回退**（v2 preview → v1）            | P1     |
| 4   | **四档权限 + 路径范围控制自动批准**                   | P1     |
| 5   | **本地服务默认 localhost + 配对码 + 配对码不进日志**  | **P1** |
| 6   | **Chat ⇄ Terminal 共享同一会话**                      | P2     |
| 7   | **Design Mode：点选元素取样式**                       | P2     |
| 8   | **Coordinator / Worker 角色显式化**                   | P1     |

---

## 五、一条重要的产品判断

T3 的 README 里有一句值得单独拎出来：

> "**Your subscriptions.** T3 Code does not resell tokens. It drives the agents you are already signed in to."

**"不转售 token"** 是一个清晰的定位：它不做模型层，只做控制层。

这与 Minds 的 [ADR-0001](../process/adr/0001-integrate-omp-via-official-rpc.md) 完全一致：**Runtime 的能力归 Runtime，Minds 只做工作台**。

> 反面案例是那些"自带 API key、按 token 加价"的产品 —— 它们无法利用用户已有的订阅，也把成本结构绑在自己身上。
