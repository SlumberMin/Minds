# Claude Code 机制分析

> 对象：本机安装的 Claude Code **2.1.334**（user 目录中已有 2.1.318 写下的会话），配置目录 `~/.claude`。
>
> 证据等级：**【本机】** = 直接读取 `~/.claude` 下的配置、会话 JSONL 或运行 `claude --help`；【推断】= 基于记录字段的语义推断。
> 只读分析；未发送模型请求，凭据已脱敏。

## 1. 会话存储：JSONL 树 + 每类关注点单独记记录【本机】

路径：`~/.claude/projects/<cwd 编码>/<session-uuid>.jsonl`

一个真实会话（158 条记录）的 `type` 分布：

| type                               | 条数    | 作用                                                                                        |
| ---------------------------------- | ------- | ------------------------------------------------------------------------------------------- |
| `mode`                             | 12      | 会话模式                                                                                    |
| `permission-mode`                  | 12      | **权限模式变化**（可中途改）                                                                |
| `atis-latch`                       | 12      | 内部状态闩锁                                                                                |
| `file-history-snapshot`            | 4       | **文件快照**（checkpoint）                                                                  |
| `file-history-delta`               | 2       | 文件增量快照                                                                                |
| `user` / `assistant`               | 19 / 24 | 对话消息                                                                                    |
| `attachment`                       | 30      | 附件                                                                                        |
| `last-prompt`                      | 14      | 最后提示词指针（`leafUuid`）                                                                |
| `system`                           | 5       | 系统事件                                                                                    |
| `cost-state`                       | 2       | **成本累计**（`totalCostUSD`、`totalAPIDuration`、`totalLinesAdded/Removed`、`modelUsage`） |
| `tools-used`                       | 2       | 工具使用摘要                                                                                |
| `api-request-shape`                | 1       | **请求结构哈希**（`shapeHash`、`shape`）                                                    |
| `api-request-blob` / `api-request` | 15 / 4  | 请求体引用（`hash`、`keep`、`tail`、`cacheControl`、`requestDigest`）                       |

### 1.1 三个关键字段

| 字段                            | 出现次数 | 含义                                              |
| ------------------------------- | -------- | ------------------------------------------------- |
| `parentUuid` / `uuid`           | 78 / 78  | **树形结构**：每条消息指向父节点，分叉与回退靠它  |
| `gitBranch` + `cwd` + `version` | 78       | 每条消息都记录当时的仓库分支、工作目录与 CLI 版本 |
| `perTurnEffort` / `effort`      | 24 / 24  | **每回合的推理强度**，与模型配置一起落库          |
| `thinkingDurationMs`            | 7        | 思考耗时                                          |
| `promptCacheRequested`          | 7        | 本次请求是否请求了提示词缓存                      |
| `permissionDecision`            | 5        | 审批决策（在会话里留痕）                          |

### 1.2 对 Minds 的意义

这套记录设计的核心思想是：**把"可审计"拆到每一类关注点上，各记各的记录类型**，而不是把一切塞进 message content。

- 成本 → `cost-state`
- 缓存 → `api-request-shape` / `api-request-blob`
- 文件 → `file-history-snapshot` / `delta`
- 权限 → `permission-mode` / `permissionDecision`
- 结构 → `parentUuid`

Minds 的会话视图可以照此做**多轨视图**：对话轨、工具轨、成本轨、文件轨、权限轨。OMP 的事件流已经提供了大部分原始事件，缺的是"按轨归档"的呈现层。

> 特别注意 `api-request-shape`（请求结构哈希）：这是判断"这次请求的前缀是否与上次一致"的直接手段，也就是**缓存命中归因的底层依据**。这印证了 [07 的 D3](../07-mechanisms-to-adopt.md)。

## 2. 扩展面：五个目录，五种扩展【本机】

| 目录             | 内容         | 格式                                                                                                |
| ---------------- | ------------ | --------------------------------------------------------------------------------------------------- |
| `agents/`        | 子代理定义   | Markdown + frontmatter（`name`、`description`、`color`），`description` 里内嵌 `<example>` 用法示例 |
| `commands/`      | 斜杠命令     | Markdown + frontmatter（`description`、**`allowed-tools`**、`argument-hint`）                       |
| `output-styles/` | 输出风格     | Markdown + frontmatter（`name`、`description`），正文是行为规范                                     |
| `hooks/`         | 生命周期钩子 | 被 `settings.json` 引用                                                                             |
| `plugins/`       | 插件与市场   | `known_marketplaces.json` + `marketplaces/` + 缓存                                                  |

### 2.1 `allowed-tools` 是命令级权限【本机】

`commands/zcf/git-commit.md` 的 frontmatter：

```yaml
allowed-tools: Read(**), Exec(git status, git diff, git add, git restore --staged, git commit, git rev-parse, git config), Write(.git/COMMIT_EDITMSG)
argument-hint: [--no-verify] [--all] [--amend] [--signoff] [--emoji] [--scope <scope>] [--type <type>]
```

三个可吸收的设计：

1. **命令自带工具白名单**，且精确到子命令（`Exec(git status, git diff, ...)`），不是笼统的 "Bash"。
2. **`Write(.git/COMMIT_EDITMSG)`** —— 文件写入限定到具体路径。
3. **`argument-hint`** 让 UI 能渲染参数提示，而不是让用户猜。

> 这正是 Minds 需要的"斜杠命令 / 工作流"权限模型：**命令声明它需要什么，宿主据此授权**，而不是运行时弹一堆审批。

### 2.2 子代理的 `description` 写法值得抄【本机】

`agents/zcf/plan/planner.md` 的 description 不是一句话，而是多个 `<example>`：

```
Context: 用户提出复杂功能需求
user: '...'
assistant: '我将使用任务拆解规划代理...'
<commentary>Since the user is presenting a complex feature request ...</commentary>
```

作用：**描述里塞 few-shot 触发示例**，让主 Agent 判断"何时该委派"更准。这与 WorkBuddy 技能的"触发词"同源，但更结构化。

### 2.3 输出风格文件【本机】

`output-styles/engineer-professional.md`：

```yaml
name: engineer-professional
description: 专业的软件工程师，严格遵循 SOLID、KISS、DRY、YAGNI 原则...
```

正文是行为规范，第一条就是"危险操作确认机制"（列出高风险操作清单）。这说明 **output style 不只是语气，还包括安全行为**。Minds 可以把"回答风格"与"安全策略"分开成两个可切换的用户配置，而不是混在一个 prompt 里。

## 3. Hooks：matcher + 命令 + 超时 + 状态提示【本机】

`settings.json` 中的真实配置：

```jsonc
"hooks": {
  "PreToolUse": [{
    "matcher": "Grep|Glob|Bash",
    "hooks": [{
      "type": "command",
      "command": "node \"C:/Users/Lie/.claude/hooks/gitnexus/gitnexus-hook.cjs\"",
      "timeout": 10,
      "statusMessage": "Enriching with GitNexus graph context..."
    }]
  }],
  "PostToolUse": [{ "matcher": "Bash", "hooks": [{ ..., "statusMessage": "Checking GitNexus index freshness..." }] }]
}
```

可吸收的四点：

1. **`matcher` 是工具名正则**（`Grep|Glob|Bash`），不是单独的分类。
2. **`statusMessage`**：hook 运行期间给用户一句明确的状态 —— 这对 GUI 极重要。没有它，用户只会看到界面卡住。
3. **`timeout` 以秒计**。
4. **hook 是外部进程**（node 脚本），不是宿主内函数 —— 语言无关、可独立测试。

> 结合 [底稿] 的五家收敛结论：hooks 的 schema 已经跨产品统一（Claude / Codex / Gemini / Crush / opencode）。Minds 若做 hooks，应直接采用这套字段名与 exit code 语义（0 成功、2 阻断、其他警告）。

## 4. 权限模式是会话内可变状态【本机 + 推断】

会话记录里 `permission-mode` 出现 12 次，且 `mode` 与 `permission-mode` 是**独立记录类型**。含义：

- 权限模式不是启动时定死的，而是**会话内的可变状态**，每次变化都留痕。
- 本机 settings 中有 `skipDangerousModePermissionPrompt: true` 与 `CLAUDE_CODE_AUTO_MODE_SERVER: "0"`，说明存在"危险模式"与"自动模式"两个开关维度。

> 对 Minds：权限模式应作为**会话级状态**展示在界面上（如顶栏徽章），并记录变更历史；而不是藏在设置深处。

## 5. 对 Minds 的启示

| #   | 启示                                                       | 落点                               |
| --- | ---------------------------------------------------------- | ---------------------------------- |
| 1   | 会话按关注点分记录类型（成本 / 缓存 / 文件 / 权限 / 结构） | 会话多轨视图（Phase 2）            |
| 2   | `parentUuid` 树形 + `leafUuid` 指针                        | 分支导航 UI（Phase 2）             |
| 3   | 命令级 `allowed-tools`（精确到子命令与路径）               | 斜杠命令 / 工作流权限（Phase 4）   |
| 4   | hook 的 `statusMessage` + `timeout` + matcher              | hooks 总线（Phase 4）与长任务反馈  |
| 5   | 子代理 description 内嵌 `<example>`                        | Agent 定义编辑器（Phase 3）        |
| 6   | 输出风格 = 行为规范（含安全清单），可与语气分离            | 设置页"风格 / 安全"分栏（Phase 3） |
| 7   | 权限模式是会话级可变状态并留痕                             | 顶栏徽章 + 变更历史（Phase 2）     |
| 8   | `api-request-shape` 哈希用于缓存归因                       | 用量面板（Phase 2）                |

## 6. 与 OMP 的对比

| 维度     | Claude Code                                         | OMP                                            |
| -------- | --------------------------------------------------- | ---------------------------------------------- |
| 会话格式 | JSONL，多记录类型                                   | JSONL 树，entry 类型较集中                     |
| 树形     | `parentUuid`                                        | `id` / `parentId` + leaf                       |
| 扩展     | agents / commands / output-styles / hooks / plugins | agents / skills / extensions / hooks / plugins |
| 命令权限 | `allowed-tools` frontmatter                         | 工具级 tier + policy                           |
| 缓存归因 | `api-request-shape` 显式记录                        | 由 Runtime 内部处理                            |
| 协议     | 无公开 GUI 协议（以 CLI/PTY 为主）                  | 有 RPC                                         |

> Claude Code 的强项是**关注点分离的记录与命令级授权**；OMP 的强项是**协议化**。Minds 应"用 OMP 的协议，学 Claude 的记录与授权粒度"。
