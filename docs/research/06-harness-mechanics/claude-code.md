# Claude Code 2.1.334 机制考古

> 对象：本机安装的 `claude.exe`（WinGet 包 `Anthropic.ClaudeCode`，`claude --version` = `2.1.334 (Claude Code)`），配置目录 `~/.claude`。
> 方法：只读。运行了 `claude --help` / `claude agents --help` / `claude plugin --help`（无状态写入），读取 `~/.claude/**`、`~/.claude.json`、`~/.cc-switch/**`，以及安装目录 419 MB 的 `claude.exe`（Bun 单文件 bundle，字符串可用 `grep`/偏移读取）。未执行 `claude -p`。
> 下文"bundle@偏移"指 `claude.exe` 中该字符串的字节偏移，可用 `python -c "open('claude.exe','rb').read()[偏移-200:偏移+400]"` 复核。

## 证据等级

| 标记         | 含义                                                                                |
| ------------ | ----------------------------------------------------------------------------------- |
| **【实测】** | 本机运行命令或读取本机文件的直接输出，带 `文件:行号` 或 bundle 偏移                 |
| **【文档】** | 安装目录/插件里随包分发的说明文本（本质仍是本机文件，但属"官方自述"而非运行时行为） |
| **【推断】** | 由字段/代码结构推断，未做运行时验证                                                 |
| **未核实**   | 找不到证据                                                                          |

---

## 1. 会话与状态模型

### 1.1 `projects/`：按 cwd 编码的目录 + 每会话一个 JSONL 事件流【实测】

目录名是 cwd 的**有损编码**：非字母数字字符折叠为 `-`（`D:\Users\Lie\Desktop\polymarket` → `D--Users-Lie-Desktop-polymarket`，`projects/` 下实测存在同名目录）。每个会话一个 `<uuid>.jsonl`；同名目录旁还有 `<uuid>/` 子目录存 `subagents/`、`tool-results/`（见 `projects/D--Users-Lie-Desktop-polymarket/810b74d8-.../`）。

转录是**追加式 JSONL，每行一个事件，用 `type` 区分**。抽查 `projects/D--Users-Lie-Desktop-polymarket/810b74d8-2d7d-40dd-bd44-a136e64ab3b4.jsonl`（1672 行）得到 13 种 `type`：`assistant` 562、`attachment` 287、`user` 281、`last-prompt` 92、`mode` 88、`permission-mode` 88、`atis-latch` 88、`ai-title` 87、`file-history-delta` 38、`queue-operation` 26、`system` 19、`file-history-snapshot` 13、`cost-state` 3。

单条消息的骨架（第 5 行，真实原文节选）：

```json
{
	"parentUuid": null,
	"isSidechain": false,
	"promptId": "343b...",
	"type": "user",
	"message": { "role": "user", "content": "你知道poly market吗…" },
	"uuid": "978cbe87-...",
	"timestamp": "2026-11-06T06:13:18.516Z",
	"permissionMode": "auto",
	"origin": { "kind": "human" },
	"promptSource": "typed",
	"turnOrigin": "human",
	"turnPosition": { "promptIndex": 1, "turnIndex": 1 },
	"userType": "external",
	"entrypoint": "cli",
	"cwd": "D:\\Users\\Lie\\Desktop\\polymarket",
	"sessionId": "810b74d8-...",
	"version": "2.1.292",
	"gitBranch": "HEAD"
}
```

要点：`parentUuid`+`uuid` 构成**树**（该文件 1149 个带 uuid 的节点、1136 个父节点、12 个分叉点），`last-prompt` 记 `leafUuid` 指向当前叶子；每个节点都冗余记录 `cwd/gitBranch/version`，所以同一文件可跨版本、跨分支、跨目录续写。

`system` 事件有明确的子类型。压缩边界是一等公民（`projects/D--Users-Lie-Desktop-----/4333c38f-...jsonl:153`）：

```json
{"type":"system","subtype":"compact_boundary","content":"Conversation compacted",
 "compactMetadata":{"trigger":"auto","preTokens":368789,"postTokens":23376,
 "cumulativeDroppedTokens":345413,"durationMs":57256,
 "preservedSegment":{"headUuid":"...","anchorUuid":"...","tailUuid":"..."},
 "preservedMessages":{"anchorUuid":"...","uuids":[...]}}}
```

即**压缩不是删消息，而是插入边界节点 + 记录保留段**，旧行仍在盘上，可回溯。

### 1.2 `file-history/`：文件级 checkpoint，文件名 = 绝对路径的 SHA-256 前缀【实测】

每会话一个目录，内含 `<16位hex>@v<N>` 备份文件。实测 `file-history/810b74d8-.../` 共 78 个文件、38 个不同 id、版本号最高 `@v6`。

**已核实命名规则**：`trackingPath` 的 UTF-8 字节做 `sha256`，取前 16 位 hex。三组样本全部命中：

| trackingPath                                      | 文件名前缀         | 校验                |
| ------------------------------------------------- | ------------------ | ------------------- |
| `D:\Users\Lie\Desktop\polymarket\pmq\forecast.py` | `089f836e835450da` | sha256 前 16 位一致 |
| `D:\Users\Lie\Desktop\polymarket\README.md`       | `2c143f315b51e39e` | 一致                |
| `D:\Users\Lie\Desktop\polymarket\pmq\http.py`     | `48fe05b992ccf83f` | 一致                |

快照元数据存在转录里（`810b74d8-...jsonl:759`）：

```json
{
	"type": "file-history-snapshot",
	"snapshot": {
		"trackedFileBackups": {
			"pmq\\forecast.py": {
				"backupFileName": "089f836e835450da@v2",
				"version": 2,
				"backupTime": "2026-11-06T07:47:50.438Z",
				"realParentDir": "D:\\...\\pmq"
			}
		}
	}
}
```

另有 `file-history-delta`（第 228 行）记录单文件版本推进。**还原方式**：`--rewind-files`（隐藏 flag，bundle@175825284）与交互式 rewind 菜单。菜单项实测自 bundle 字符串（@190449516）：`Restore code and conversation` / `Restore conversation` / `Restore code` / `Summarize from here` / `Summarize up to here` / `Never mind`。**结论**：这是"代码与对话可分别回滚"的双轨 checkpoint，不是 git。

注意：并非所有被改文件都有备份（部分 delta 的 `backupFileName` 为 `null`），所以**不要假设任意文件都可回滚**。

### 1.3 `shell-snapshots/`、`session-env/`【文档+实测】

- `shell-snapshots/` 实测仅 1 个文件 `login-path-<hash>.sh`，内容是一行 PATH 注释 + export。bundle 自述（@176891867）："Each Bash command first runs a snapshot … of the shell setup (aliases, functions, options)"——即每次 Bash 调用前 source 一份登录壳环境快照，保证非交互 shell 也有用户 PATH/别名。
- `session-env/` 实测是**空目录**（3 个会话各一个空文件夹）。bundle 自述（@176893040）：该目录下的脚本会在 Bash 命令前被执行，因此工具不允许直接写；要持久化环境变量，应由 `SessionStart` hook 往 `$CLAUDE_ENV_FILE` 追加 `export` 行。这解释了"为什么这里空"——本机没有用这个机制。

### 1.4 恢复/分叉【实测 CLI】

`claude --help` 明确：`-c/--continue` 续当前目录最近会话；`-r/--resume [value]` 按 ID 或名字恢复或弹列表；`--fork-session` "When resuming, create a new session ID instead of reusing the original"；`--session-id <uuid>` 指定 UUID。转录层的对应实现是 `isSidechain` 标记与 `subagents/agent-*.jsonl` 独立文件（实测 `spawnDepth:1` 写在 `agent-*.meta.json` 里）。

---

## 2. Agent / Subagent 机制

### 2.1 定义文件格式【实测 + 文档】

`~/.claude/agents/` **支持嵌套子目录**（实测 `agents/zcf/common/`、`agents/zcf/plan/`），每个 `.md` 一个 agent。`agents/zcf/common/get-current-datetime.md:1-6`：

```yaml
---
name: get-current-datetime
description: 执行日期命令并仅返回原始输出。不添加格式、标题、说明或并行代理。
tools: Bash, Read, Write
color: cyan
---
```

官方随包文档（`plugins/.../plugin-dev/skills/agent-development/SKILL.md:52-140`）给出的字段与约束：`name`（必填，3-50 字符，小写字母/数字/连字符）、`description`（必填，"loaded into context whenever the agent is registered"）、`model`（`inherit|sonnet|opus|haiku`）、`color`（6 色）、`tools`（可选数组，省略=全部）。**正文 Markdown 即该 agent 的 system prompt**（同文件 :65）。

bundle 里的内部 schema 更全（@344844479 的 `Rs` 数组）：`name, description, prompt, tools, disallowedTools, model, effort, permissionMode, mcpServers, hooks, maxTurns, autoCompactWindow, skills, initialPrompt, memory, background, omitClaudeMd, isolation`。`permissionMode` 枚举含 `dontAsk/auto/default/acceptEdits/plan/bypassPermissions`。

### 2.2 内置类型【实测：转录里的 agent listing】

`810b74d8-...jsonl:8` 的 `agent_listing_delta` 记录了本机当时可用的 10 种：`claude`（catch-all，Tools: *）、`claude-code-guide`、`Explore`（只读搜索，Tools 标注为"全部工具除 Edit/Write 等"）、`general-purpose`、`get-current-datetime`、`init-architect`、`Plan`、`planner`、`statusline-setup`、`ui-ux-designer`。对照本机 `~/.claude/agents/` 实有 4 个定义（`get-current-datetime`、`init-architect`、`planner`、`ui-ux-designer`），其余 6 个为内置——即该列表是**合并视图**，不是磁盘镜像。

bundle 中可枚举到内置定义（`agentType:"..."` 字面量）：`general-purpose`、`Explore`、`Plan`、`statusline-setup`、`claude`、`main-session`、`subagent`、`teammate`、`comment-thread-analyst`、`fork`。其中 `Explore`/`Plan` 用 `disallowedTools` 反向限定（禁写），`statusline-setup` 硬编码 `tools:["Read","Edit"]`、`model:"sonnet"`、`color:"orange"`（@357349556）。

### 2.3 调用、并行与嵌套【实测】

工具名是 **`Agent`**（不是早期的 `Task`）。实测一次调用的入参：`{"description","subagent_type","prompt","run_in_background"}`；返回 `{"isAsync":true,"status":"async_launched","agentId":"afce86cc...","resolvedModel":"claude-opus-5-5"}`（`810b74d8-...jsonl:173`）。未传 `run_in_background` 时同步返回。

并发与深度上限有明确环境变量（bundle@359066645、@353922984）：

| 变量                                    | 默认值                                                                   | 证据             |
| --------------------------------------- | ------------------------------------------------------------------------ | ---------------- |
| `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`  | **20**（`var q9t=20; … ?? q9t`）                                         | bundle@359066645 |
| `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`  | **3**（`var n=3` + GrowthBook 覆盖）                                     | bundle@353922984 |
| `CLAUDE_CODE_MAX_SUBAGENTS_PER_SESSION` | 未核实（存在于 allowlist，未找到默认值）                                 | bundle 白名单    |
| 超限提示                                | "subagent limit reached. You can run N subagents at once. Do not retry." | bundle@181314079 |

**嵌套**：`spawnDepth` 字段 + depth 上限 3 说明支持"子代理再开子代理"，但有限深。**并行**：主 prompt 明确要求独立工具调用并行（`cc-arch` 抽取 @181501792："If you intend to call multiple tools and there are no dependencies between them, make all independent tool calls in parallel"）。后台子代理的 transcript 独立落盘在 `<session>/subagents/agent-<id>.jsonl`，元数据在 `.meta.json`（实测 `{"agentType":"general-purpose","spawnDepth":1,"requestShape":"background","requestNonInteractive":true}`）。

---

## 3. Skills 机制

### 3.1 目录与 frontmatter【实测】

`~/.claude/skills/<name>/SKILL.md`（62 个本机技能）。frontmatter 键统计：`name` 62、`description` 62、`metadata` 12、`license` 7、`argument-hint` 6、`allowed-tools` 1。

`skills/academic-research-suite/SKILL.md:2-20` 是唯一带 `allowed-tools` 的样本：

```yaml
name: academic-research-suite
description: >
  ARS-Codex research, writing, ... (多行，含中英韩触发词)
metadata: { ... }
allowed-tools: Read, Glob, Grep, WebSearch, Bash(uv *), Bash(python *), Bash(python3 *)
```

bundle 里的完整 skill frontmatter schema（@181404596 起）确认字段：`name`、`description`（"One-line summary shown in listings and the Skill tool"）、`model`、**`allowed-tools`**、`disallowed-tools`（下一条消息清除）、`argument-hint`、`disable-model-invocation`、`user-invocable`、`effort`、`shell`，以及 skill 专属的 `when_to_use`、`paths`（glob，只有模型碰到匹配文件才加载）、`hooks`（激活期间注册）、**`context: inline|fork`**（`fork` 则开子代理）、`agent`、`background`。

### 3.2 渐进披露：三层 + 预算化【文档 + 实测】

官方随包文档 `plugin-dev/skills/skill-development/SKILL.md:77-86` 写明三层：

1. metadata（name+description）**常驻**，约 100 词；
2. SKILL.md 正文，触发时加载，<5k 词；
3. bundled resources（`scripts/`、`references/`、`assets/`）按需加载，"unlimited because scripts can be executed without reading into context window"。

实测印证：本机转录 `810b74d8-...jsonl:9` 有一条 `attachment` type=`skill_listing`，`content` 仅 7797 字符——即**每轮只注入名字+一行描述**，不是全文。

预算有显式旋钮（bundle@184143860）：`skillListing` 占上下文窗口的比例，默认 **1%**；"When the listing exceeds this, descriptions are shortened to fit"。另有 per-skill 覆盖（@184158780）：`name-only` / `user-invocable-only`（对模型隐藏但保留 `/name`）/ `off`。

---

## 4. Hooks 机制

### 4.1 配置结构【实测】

`settings.json:8-35` 的真实配置：

```jsonc
"hooks": {
  "PreToolUse": [{ "matcher": "Grep|Glob|Bash", "hooks": [{
      "type": "command",
      "command": "node \"C:/Users/Lie/.claude/hooks/gitnexus/gitnexus-hook.cjs\"",
      "timeout": 10, "statusMessage": "Enriching with GitNexus graph context..." }]}],
  "PostToolUse": [{ "matcher": "Bash", "hooks": [{ ... }] }]
}
```

即 `{事件名: [ {matcher, hooks:[{type,command/props,timeout,statusMessage}]} ]}`。`settings.json.bak:151-193` 还有 32 条 `permissions.allow` 与 `statusLine` 供对照。

### 4.2 事件全集【实测：bundle 表】

bundle@385195308 起是完整事件注册表，逐项抄录：

`PreToolUse`、`PostToolUse`、`PostToolUseFailure`、`PostToolBatch`、`PermissionDenied`、`Notification`、`UserPromptSubmit`、`UserPromptExpansion`、`SessionStart`、`Stop`、`StopFailure`、`SubagentStart`、`SubagentStop`、`PreCompact`、`PostCompact`、`PreModelSwitch`、`PostModelSwitch`、`SessionEnd`、`PermissionRequest`、`Setup`、`TeammateIdle`、`TaskCreated`、`TaskCompleted`、`Elicitation`、`ElicitationResult`、`ConfigChange`、`InstructionsLoaded`、`WorktreeCreate`、`WorktreeRemove`、`CwdChanged`、`FileChanged`、`DirectoryAdded`、`MessageDisplay`、`PreSkillShellCommand`。

### 4.3 matcher 语义【实测 + 文档】

- 字符串，**管道分隔多个工具名**，空串或 `*` = 全部；实现是 `matcher.split("|")`（bundle@356006627）。
- 支持正则：官方随包 `hook-development/SKILL.md:406-421` 举例 `"mcp__.*__delete.*"`；"Matchers are case-sensitive"（同文件 :424 附近）。
- 非工具事件用专用枚举：`SessionStart` → `startup|resume|clear|compact|fork`；`PreCompact/PostCompact` → `manual|auto`；`Setup` → `init|maintenance`；`ConfigChange` → `user_settings|project_settings|local_settings|policy_settings|skills`；`InstructionsLoaded` → `session_start|nested_traversal|path_glob_match|include|compact`。

### 4.4 输入 / 输出契约【实测：bundle 事件表原文】

每个事件的描述字符串即契约。`PreToolUse`（@190617015）：

```
Input to command is JSON of tool call arguments.
Exit code 0 - stdout/stderr not shown
Exit code 2 - show stderr to model and block tool call
Other exit codes - show stderr to user only but continue with tool call
```

**exit code 语义是逐事件不同的**——这是最容易抄错的地方：

| 事件             | 0                   | 2                                    | 其他                 |
| ---------------- | ------------------- | ------------------------------------ | -------------------- |
| PreToolUse       | 静默                | 阻断工具调用，stderr 给模型          | 只给用户看，调用继续 |
| PostToolUse      | 静默                | stderr 立即给模型                    | 同上                 |
| PostToolBatch    | 静默                | **停止 agentic loop**                | 同上                 |
| UserPromptSubmit | stdout 给模型       | 阻断、擦除原 prompt、stderr 只给用户 | 同上                 |
| SessionStart     | stdout 给模型       | stderr 只给用户                      | 同上                 |
| Stop             | —                   | 阻止结束（继续循环）                 | 同上                 |
| SubagentStop     | 静默                | stderr 给子代理，令其继续            | 同上                 |
| PreCompact       | stdout 作为压缩指令 | 阻断压缩                             | 同上                 |
| TeammateIdle     | 静默                | 阻止 idle，队友继续干活              | 同上                 |

JSON 输出契约（随包 `hook-development/SKILL.md:302` + bundle@178264292 的 "Hooks can return JSON to control behavior" 模板）：`systemMessage`、`continue`、`stopReason`、`suppressOutput`、`decision`、`reason`、`hookSpecificOutput{ hookEventName, additionalContext, permissionDecision, permissionDecisionReason, updatedInput }`。`PermissionRequest` 走 `hookSpecificOutput.decision: allow|deny`。

`timeout` 单位是**秒**（bundle 的 hook schema："Timeout in seconds for this specific command"），`statusMessage` 是 spinner 文案。另有 `async`、`asyncRewake`（后台跑、exit 2 时唤醒模型）、`once`、`if`（permission-rule 语法前置过滤，"Avoids spawning hooks for non-matching commands"）、`onFailure: continue|block`。

四种 hook 类型：`command`、`prompt`（LLM 判定，仅 Pre/PostToolUse、PermissionRequest）、`agent`（带工具的子代理判定，同上，默认 Haiku，默认超时 60s）、`http`。

---

## 5. 权限与审批

### 5.1 `permissions` 结构【实测 + 文档】

`settings.json.bak:151-187` 实测含 `allow`（32 项，含 `Bash`、`Edit`、`Read`、`Skill`、`Task*`、`mcp__*`）、`deny`（空）。bundle 内置的 settings 参考模板（@365082189）给出完整形态：

```json
"permissions": {
  "allow": ["Bash(npm *)", "Edit(.claude)", "Read"],
  "deny": ["Bash(rm -rf *)"],
  "ask": ["Edit(//etc/*)"],
  "defaultMode": "default" | "plan" | "acceptEdits" | "dontAsk",
  "additionalDirectories": ["/extra/dir"]
}
```

规则语法（同段原文）：

- 精确：`Bash(npm run test)`
- 前缀通配：`Bash(git *)`，空格是**词边界**；`Bash(cmd sub*)` 会误匹配 `cmd subx`；尾缀 `:*` 等价
- 仅工具名：`Read` = 该工具全部操作
- 路径 glob：`Edit(src/**)`；**注意** `Edit(path)` 覆盖所有写文件工具（Write/Edit/NotebookEdit），`Read(path)` 覆盖读；而 `Write(path)`/`Glob(path)` 规则**不参与**文件权限匹配（原文如此）
- 危险模式：`Bash(npm *)` 里的 `*` 也匹配空格，可被"插入参数"绕过；`git -c`/`--exec-path` 能执行任意命令——bundle 会给 allow 规则打 `securityNotice` 警告

`defaultMode` 六态（SDK 描述 @184364468）：`default`、`acceptEdits`、`bypassPermissions`、`plan`、`dontAsk`、`auto`（模型分类器决定）。

### 5.2 `--allowedTools` 语义【实测 CLI】

`claude --help`："Comma or space-separated list of tool names to allow (e.g. "Bash(git *) Edit")"。它是**进程级 pre-approval**，与 settings 的 `permissions.allow` 同语法，只是来源不同（内部记为 `flagSettings`）。对应还有 `--disallowedTools`、`--tools`（决定"有哪些工具"而非"允不允许"）、`--permission-mode`、`--dangerously-skip-permissions`。

企业策略可以整体废除它（bundle@184169300 附近）："When true (and set in managed settings), permission rules from user, project, local, and --settings files and allow rules from --allowedTools are ignored"，同一段还说 skills/commands 的 `allowed-tools` frontmatter 也会被忽略。**这说明 Claude Code 把"flag / settings / skill frontmatter"三类 allow 来源放在同一张策略盘上统一压制**。

### 5.3 "记住选择"【实测】

审批对话框的候选行由 `addRules` 建议生成，目的地是 **`localSettings`**（`.claude/settings.local.json`）或 `userSettings`（`~/.claude/settings.json`）。bundle@382046687、@190324984 实测文案：

- `Yes, and don't ask again for any {tool} command`
- `Yes, and don't ask again for: {ruleContent}`
- `Yes, and always allow access to {dir} from this project`
- `Yes, and always allow access to {dir} for this session`
- Skill 版本级：`Allow this version`（`Skill(name@sha256:…)`）
- 遥测分类：`user_temporary`（allow-once）/ `user_permanent`（always-allow）/ `user_reject`（@184364024）

所以"记住"不是布尔开关，而是**"生成一条规则并写入某个 settings 层"**——粒度可控（一次 / 本项目 / 全局 / 仅此版本 / 仅此会话）。

---

## 6. 输出风格与提示词可控性

### 6.1 `output-styles/` 格式【实测】

6 个本机文件，frontmatter 只有 `name` + `description`，正文即行为规范（`output-styles/engineer-professional.md:1-20`，正文第一条是"危险操作确认机制"清单）。bundle 的 schema（@186243084）多两个键：`keep-coding-instructions`（true = 默认编码指令保留，与风格并存）、`force-for-plugin`（仅插件内置风格）。

内置风格 4 个（bundle@356216935 附近）：`Proactive`、`Concise`、`Explanatory`、`Learning`，均 `keepCodingInstructions:true`，且各自带 `turnReminder` / `waitingTurnReminder`——**风格不仅改 system prompt，还会在每回合追加提醒**。默认值 `"default"` 映射到 `null`（无覆盖）。

### 6.2 系统提示词模板可读性【实测】

bundle 明文可读，未加密。开头三变体（@351725189）：

```
ne = "You are Claude Code, Anthropic's official CLI for Claude."
Ie = "You are Claude Code, Anthropic's official CLI for Claude, running within the Claude Agent SDK."
Re = "You are a Claude agent, built on Anthropic's Claude Agent SDK."
```

选择逻辑：Vertex → `ne`；非交互且有 `--append-system-prompt` → `Ie`；否则非交互 → `Re`；交互 → `ne`。

提示词按块拼接，块间用 `__SYSTEM_PROMPT_DYNAMIC_BOUNDARY__`（bundle@175937520）切"静态前缀 / 动态尾部"，用于 prompt cache 分层。可读到的段落包括 `# Tone and style`（@181503100；禁 emoji、回复简短、引用必须 `file_path:line_number`、工具调用前不用冒号）、`# Harness`（@357274351；工具在权限模式下运行、被拒不要原样重试、独立调用可并行）、`# Delivering work`（@357275367，"act, don't re-derive"）等。

### 6.3 提示词注入面【实测 CLI】

`--system-prompt` / `--append-system-prompt`（及未列入 help 但存在的 `--system-prompt-file` / `--append-system-prompt-file`，bundle@175824380）。`--system-prompt-snapshot on|off` 是很有意思的设计：**首次请求把渲染后的 system prompt 记录一次，之后（含 resume）原样重发**，直到压缩；`off` 才每次重渲染——目的是稳定前缀、提升缓存命中。`--exclude-dynamic-system-prompt-sections` 则把 cwd/env/git 状态从 system prompt 挪到首条 user 消息，同样为跨用户缓存复用。

`--bare` 是为"提示词完全可控"准备的：跳过 hooks、LSP、plugin sync、attribution、auto-memory、CLAUDE.md 自动发现，设 `CLAUDE_CODE_SIMPLE=1`，要求显式给 `--system-prompt`/`--add-dir`/`--mcp-config`/`--settings`/`--agents`/`--plugin-dir`。

---

## 7. 其他值得吸收的机制

### 7.1 插件与 marketplace【实测】

`plugins/known_marketplaces.json:1-10` 只有一条：`claude-plugins-official`，source 为 `github: anthropics/claude-plugins-official`。其 `.claude-plugin/marketplace.json`（4421 行）是**目录清单**：316 个插件、8 类 category（development 123、productivity 70、database 38、monitoring 22、security 18、design 9、deployment 9、未分类 14），source 类型分布 `url` 161 / `git-subdir` 99 / 内联字符串 55 / `command` 1。本机已拉取 43 个插件目录。

单个插件结构（随包 `plugin-structure/SKILL.md:36-50`）：`.claude-plugin/plugin.json`（必填，仅 `name` 必须）+ 根级 `commands/`、`agents/`、`skills/`、`hooks/hooks.json`、`.mcp.json`、`scripts/`。`plugin.json` 可用 `commands`/`agents`/`hooks`/`mcpServers` 指定额外路径，且"custom paths supplement defaults—they don't replace them"。路径占位符 `${CLAUDE_PLUGIN_ROOT}` 用于可移植引用。

### 7.2 自定义斜杠命令【实测】

`commands/zcf/git-commit.md:1-12`：

```yaml
description: 仅用 Git 分析改动并自动生成 conventional commit 信息...
allowed-tools: Read(**), Exec(git status, git diff, ...), Write(.git/COMMIT_EDITMSG)
argument-hint: [--no-verify] [--all] [--amend] [--signoff] [--emoji] [--scope <scope>] [--type <type>]
```

正文支持两种嵌入：`$ARGUMENTS`（`commands/zcf/feat.md:5` 单独一行）与 **`` !`cmd` `` 内联执行并注入 stdout**（bundle 中 `plugin/.../security-review` 命令即用 `` !`git diff --name-only origin/HEAD...` ``）。`disable-model-invocation: true` 可让命令只允许人类敲、模型不能通过 Skill 工具调用。

### 7.3 statusLine【实测 + 文档】

`settings.json.bak:188-192`：

```json
"statusLine": { "command": "%USERPROFILE%\\.claude\\ccline\\ccline.exe", "padding": 0, "type": "command" }
```

stdin 收到一个结构化 JSON（bundle@186496487 起的长文档）：`session_id`、`session_name`、`transcript_path`、`cwd`、`model{id,display_name}`、`workspace{current_dir,project_dir,added_dirs,repo{host,owner,name}}`、`version`、`output_style{name}`、`context_window{…}`、`rate_limits{five_hour,seven_day,spend_limit}`、`prompt_cache{caching_observed,warm,last_miss_cause}`、`agent{name,type}`、`pr{number,url,review_state}`、`worktree{…}`。**它把缓存归因和额度直接暴露给状态栏脚本**，这是"可观测性外置为脚本"的范式。

### 7.4 `--bg` 后台会话【实测】

`claude --bg` 立即返回并打印短 id；`claude attach <id>` 接管终端、`logs` 看输出、`stop` 停、`respawn` 重启、`rm` 删（保留对话可 `--resume`）、`agents --json` 列出。会话重启状态在 `~/.claude/jobs/`（bundle@176889936："Claude Code restarts background sessions from the files there"，`$CLAUDE_JOB_DIR/tmp` 是临时区）。配套 `--brief` 打开 `SendUserMessage` 工具，让模型主动给用户发消息。

### 7.5 `cc-switch` 多配置切换【实测】

本机 `~/.cc-switch/`：`settings.json` 有 `enableLocalProxy: true`、`sessionAutoSyncEnabled: true`、`showProfileSwitcher: true`、`visibleApps{claude,codex,gemini,…}`；`live-state.json` 记录每个 app 的 `mode: direct|proxy`；`cc-switch.db`（SQLite）有 18 张表，`providers` 30 行（列含 `app_type`、`settings_config`、`is_current`、`in_failover_queue`、`limit_daily_usd`）、`mcp_servers` 2 行、`proxy_request_logs`、`usage_daily_rollups` 等。

即：**把"改 `~/.claude/settings.json`"升级成"多 Provider 配置库 + 本地代理 + 用量记账 + 故障转移"**。它不改造 Claude Code，而是替换它的 env 端点。

---

## 8. 对 Minds 的启示

| #   | 启示                                                                                                   | 具体落点                                                                                                                                                                                                                             |
| --- | ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | **会话 = 追加式事件流 + `parentUuid` 树 + 独立压缩边界节点**，而不是"消息数组 + 覆盖写"                | `crates/runtime/src/` 新增 `transcript.rs`（`Event { uuid, parent_uuid, kind, payload }` + `leaf_uuid`）；`RuntimeEvent::MessageUpdated` / `TurnYielded` / `Subagent` 已存在对应语义（`docs/architecture/runtime-adapter.md:57-62`） |
| 2   | **文件 checkpoint 用"绝对路径 sha256 前 16 位 + `@vN`"命名**，与对话回滚解耦，可只回滚代码或只回滚对话 | `crates/runtime/src/checkpoint.rs`：`backup_path(root, abs_path)` 直接照抄 `sha256(abs_path)[..16]`；UI 侧在 `apps/desktop/src/features/` 加 rewind 面板，选项固定为 code / conversation / both                                      |
| 3   | **Skills 三层披露 + 1% 预算 + per-skill 覆盖**：listing 只发 name+description，正文触发才读            | `crates/runtime/src/skills.rs` 产 `SkillListing { name, description }`，把完整 `SKILL.md` 留给工具调用时读；预算常量放 settings（对应 `skillListing` 默认 0.01），超预算截断 description                                             |
| 4   | **Hooks 用外部进程 + 逐事件 exit code 表 + `statusMessage`**，权限规则可作 hook 的前置 matcher         | `crates/runtime/src/hooks.rs`：`HookSpec { event, matcher, timeout_s, status_message }`；`statusMessage` 直接映射到 `RuntimeEvent::Notice`，避免 UI"卡住无反馈"                                                                      |
| 5   | **权限 = 规则集合（allow/deny/ask + path glob）+ "记住"= 写一条规则到指定层**，而非布尔开关            | `crates/runtime/src/permissions.rs`：`Rule { tool, pattern }` 支持 `git *` 前缀与 `src/**` glob；审批弹窗返回 `PermissionUpdate::AddRule { destination: LocalSettings                                                                | UserSettings | Session }`，对应 `HostCommand::AnswerUi` |
| 6   | **statusLine 式"结构化状态 JSON 喂给外部脚本"**，把缓存命中与额度暴露出去                              | `apps/desktop/src-tauri/src/lib.rs` 增加 `status_snapshot()` 命令，返回与 bundle 文档同形的字段（`context_window`、`prompt_cache`、`rate_limits`）；`packages/ui/src/lib` 提供渲染器，默认脚本可替换                                 |

> 上表 2-5 的模块名是建议新增路径（`crates/runtime/src/` 目前只有 `discovery.rs` 与 `lib.rs`），不是现有文件。

补充两条低优先级但便宜：`--bare` / `--safe-mode` 式的"全关自定义、只留显式注入"启动档位，对排障与可复现评测极有用；`--system-prompt-snapshot on` 的"首次渲染即冻结"策略，是做 prompt cache 命中率优化的最低成本手段。

---

## 9. 未核实项

- `CLAUDE_CODE_MAX_SUBAGENTS_PER_SESSION` 的默认值（变量存在，未见赋值）。
- `file-history` 的清理策略（`settings` 中只见 transcript 保留 30 天的说明，@184137500；file-history 未见 TTL）。
- `session-env/` 在本机为空，无法实测其注入顺序。
- 各 hook 事件的完整 JSON 字段（只拿到事件表的一句话描述，未逐一验证 schema）。
- `output-styles` 的 `force-for-plugin` 实际行为（仅见 schema 描述）。
