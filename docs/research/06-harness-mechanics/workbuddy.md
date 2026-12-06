# WorkBuddy 机制分析

> 对象：本机安装的 WorkBuddy（腾讯，MiniMax-M3 驱动），用户目录 `~/.workbuddy`。
>
> 证据等级：**【本机】** = 直接读取 `~/.workbuddy` 下的配置、插件目录与会话文件；【推断】= 基于结构推断。
> 只读分析，未修改任何文件。

## 1. 它是什么

WorkBuddy 是面向办公场景的 Windows 桌面 Agent（内置 Office 文档、表格、PPT、微信支付、企业微信等插件）。它的状态目录是本次调研中**结构最完整**的一个，几乎覆盖了一个成熟 Agent 产品需要的全部状态类别。

## 2. 状态目录：一张"Agent 产品状态清单"【本机】

`~/.workbuddy/` 的目录名本身就是一份功能清单：

| 类别     | 目录 / 文件                                                                           | 作用                         |
| -------- | ------------------------------------------------------------------------------------- | ---------------------------- |
| 人设     | `SOUL.md`、`IDENTITY.md`、`USER.md`、`MEMORY.md`                                      | 四层人设/记忆（详见 §3）     |
| 配置     | `settings.json`、`models.json`、`mcp.json`、`settings.json`                           | 主配置、模型、MCP            |
| 权限     | `settings.json` 内 `sandbox.orderedRules`、`mcp-approvals.json`                       | 逐路径沙箱规则、MCP 审批记录 |
| 技能     | `skills/`、`skill-cloud-sync/`                                                        | 本地技能 + 云端同步          |
| 插件     | `plugins/`（含 `marketplaces/`、`configured-plugins.json`、`installed_plugins.json`） | 插件市场与已安装清单         |
| 会话     | `sessions/<pid>.json`、`workbuddy.db`                                                 | 会话注册表 + 主数据库        |
| 任务     | `tasks/<uuid>/`                                                                       | 任务工作目录                 |
| 计划     | `plans/<name>.md`                                                                     | 结构化实施计划               |
| 文件历史 | `file-history/<uuid>/`                                                                | 文件级快照（checkpoint）     |
| 终端     | `shell-snapshots/`                                                                    | shell 状态快照               |
| 工作区   | `workspace/`、`workspace-state.json`、`projects/`                                     | 工作区状态                   |
| 浏览器   | `browser-runtime/`                                                                    | 浏览器运行时                 |
| 连接器   | `connectors/`、`connectors-marketplace/`                                              | 外部服务连接器               |
| 扩展     | `extensions/`、`extension-registry/`                                                  | 扩展与注册表                 |
| 审计     | `audit-log/`、`traces/`、`usage-log.json`                                             | 审计、链路追踪、用量         |
| 遥测     | `pending-telemetry/`、`qimei-cache.json`                                              | 待上报遥测                   |

> **启示**：这 17 类状态正好可以当作 Minds 的状态目录设计 checklist。Minds 目前只有会话与设置，Phase 2–4 会逐项补齐；建议提前定好目录命名，避免后期迁移。

## 3. 人设四层【本机】

四个文件分工明确，且都带 frontmatter：

| 文件          | frontmatter                     | 内容示例（本机）                                                                                                                    |
| ------------- | ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `SOUL.md`     | `title`、`summary`、`read_when` | 「你不是聊天机器人，你正在成为某个人」——核心价值与边界（真帮忙不表演、有观点、先自查再问、外部动作谨慎/内部动作大胆、做客人守隐私） |
| `IDENTITY.md` | `summary`、`read_when`          | 名字、物种、气质、emoji、一段自我介绍                                                                                               |
| `USER.md`     | `summary`、`read_when`          | 用户画像：称呼、职业、所在地、求职目标、竞赛、课程、硬件清单、偏好（"简洁表达、篇幅克制"）                                          |
| `MEMORY.md`   | 无                              | **跨项目长期记忆**：本机环境事实（代理端口、工具坑）、已装工具等                                                                    |

三个设计细节值得抄：

1. **`read_when` 字段**：frontmatter 声明"这个文件何时该被读"。这是比"全部塞进 system prompt"更省 token 的做法 —— 与 Skills 的渐进披露同源。
2. **MEMORY.md 记的是"环境事实"而不是"任务结论"**：例如"本机设了代理，curl 本地服务要加 `--noproxy`"。这类记忆复用价值最高，且不会随任务过期。
3. **人设文件是纯 Markdown**，用户可读可改可迁移。Minds 应把这几层做成工作区里的可编辑文件，而不是藏在 SQLite 里。

## 4. 逐路径沙箱：read / write / delete 三态【本机】

`settings.json` 的 `sandbox` 是本次调研里**最精细的权限模型**：

```jsonc
"sandbox": {
  "extraAllowWrite": ["~/AppData/Local/AgentConnectors/", "~/.tencent-cloudq", "..."],
  "orderedRules": {
    "file": {
      "presetVersion": 8,
      "customized": false,
      "rules": [
        { "id": "file-preset-140", "source": "preset",
          "path": "~/.ssh/config", "isDirectory": false,
          "read": "allow", "write": "ask", "delete": "ask" },
        { "id": "file-preset-1", "source": "preset",
          "path": "~/.ssh/", "isDirectory": true,
          "read": "ask", "write": "ask", "delete": "ask" }
      ]
    },
    "command": { ... },
    "network": { ... }
  },
  "networkDenyAllMigrated": true
}
```

关键设计：

- **三个动作分开授权**：读、写、删各有独立策略，而不是一个 `allow/deny`。读 `~/.ssh/config` 允许、写与删要问 —— 这非常符合真实风险。
- **路径级规则 + 目录级规则**：`~/.ssh/*.pub` 与 `~/.ssh/` 是两条规则，目录的读权限更严（`ask`）。规则按序匹配。
- **`source` 区分 preset 与用户自定义**：升级时可以只更新 preset，不覆盖用户改动（`customized: false` 表示用户没改过）。
- **命令与网络同样是规则表**：`orderedRules.command`、`orderedRules.network` 同构。
- **`extraAllowWrite` 白名单**：连接器需要写入特定目录时单独列出，不放大整体权限。

> 对 Minds：OMP 的审批是工具级 tier（read/write/exec），WorkBuddy 是**路径级**三态。两者互补。Minds 可以保留 OMP 的 tier 决策，同时提供**路径级可视化规则**（Phase 4 权限页），让用户看到"哪些目录会被写"。

## 5. 插件体系：marketplace + manifest【本机】

```
plugins/
├── marketplaces/
│   ├── workbuddy-builtin/          .codebuddy-plugin/marketplace.json
│   ├── codebuddy-plugins-official/
│   ├── cb_teams_marketplace/
│   ├── my-experts/                 用户自建
│   └── workbuddy-connector-plugins-official/
├── installed_plugins.json
└── configured-plugins.json
```

`marketplace.json` 结构：

```jsonc
{
	"name": "workbuddy-builtin",
	"owner": { "name": "WorkBuddy", "email": "workbuddy@tencent.com" },
	"metadata": { "version": "1.0.0", "phase": "addon-context-orchestration" },
	"plugins": [
		{
			"name": "welcomemode-code",
			"source": "./welcomemode/code",
			"version": "0.1.9",
			"category": "welcomeMode"
		},
		{
			"name": "welcomemode-design",
			"source": "./welcomemode/design",
			"version": "...",
			"category": "welcomeMode"
		}
	]
}
```

单个插件 `plugin.json`：`name / version / description / author / category / keywords`，配合 `.mcp.json` 声明 MCP 服务器、`skills/` 放技能。

**"welcomeMode" 是个有意思的模式**：同一个产品按场景（code / work / design）提供不同的**入口模式**，每个模式是一个插件包，包含自己的根 agent 与资源。这比"一个万能首页"更容易针对场景优化提示词与工具集。

## 6. 技能写法：可检索、可同步【本机】

`skills/` 下的技能 frontmatter 非常丰富：

```yaml
---
name: local-llm-gguf-sop
description: '本地大模型（llama.cpp / GGUF）下载、部署... 当用户提到"下载本地模型"... 时使用。不适用于：Ollama 方案、云端 API 调用、模型微调训练。'
version: 1.4.1
tags: [技能]
display_name: "本地大模型 GGUF 下载部署 SOP"
display_name_en: "..."
description_zh: "...触发词：下载本地模型、装个模型..."
description_en: "..."
---
```

值得抄的三点：

1. **description 里写明触发词**：`"当用户提到 X / Y / Z 时使用"`，让模型的选择更准。
2. **显式写"不适用于"**：排除邻近场景（Ollama、云端 API、微调），减少误触发。
3. **双语 display_name / description**：面向多语言用户时，元数据双语但不重复正文。

另一个技能 `windows-named-pipe-ipc` 带 `agent_created: true`，说明它是 Agent 在真实排障后自己创建的 —— 与 Qwen 的 `/learn` 同源：**让 Agent 把踩过的坑固化成技能**。

## 7. 计划与文件历史【本机】

- `plans/*.md`：结构化实施计划，含"基准 HEAD"、"已确认范围"、"核实结论表"（逐条判断"成立/部分成立/不成立"并给证据锚点）。这是把"计划"当作**可审计文档**的实践，而不是一句 todo。
- `file-history/<uuid>/`：文件级快照目录，与 Cline / Claude Code 的 checkpoint 同类。
- `shell-snapshots/`：shell 状态快照，用于恢复终端会话。

## 8. 对 Minds 的启示

| #   | 启示                                               | 落点                                               |
| --- | -------------------------------------------------- | -------------------------------------------------- |
| 1   | 状态目录按 17 类预先规划命名                       | 架构文档补一节"应用数据目录布局"                   |
| 2   | 逐路径 read/write/delete 三态规则                  | 权限页（Phase 4），以可视化规则表呈现              |
| 3   | preset 与用户自定义分离（`source` + `customized`） | 任何带默认值的配置都应记录来源，升级不覆盖用户改动 |
| 4   | welcomeMode 场景入口                               | 首页/工作区（Phase 3），按场景切换工具集与人设     |
| 5   | SKILL.md 的触发词 + 不适用场景 + 双语元数据        | 技能编辑器与校验器（Phase 4）                      |
| 6   | 计划文档化、file-history                           | 计划面板（Phase 5）、checkpoint（Phase 3）         |
| 7   | Agent 自建技能（`agent_created`）                  | "把经验固化成技能"的产品化入口（Phase 5）          |
