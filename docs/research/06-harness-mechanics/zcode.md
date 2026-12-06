# ZCode 机制分析：插件、Skills、MCP 与设计质量守门

> 对象：本机 ZCode 桌面版（`C:\Program Files\ZCode`）、`resources/glm/packages/` 下 18 个插件包、用户目录 `~/.zcode`。
>
> 证据等级：**【本机】** = 直接读取安装目录或 `~/.zcode` 的 manifest、SKILL.md、脚本、SQLite schema；**【源码】** = 从 `zcode.cjs`（15.9 MB）与 `node-repl-host/dist/mcp/server.js`（5.1 MB）中定位字符串/函数体；**【推断】** = 基于证据的语义推断；**未核实** = 无证据。
> 全程只读：未解包 `app.asar`、未修改 Program Files、未执行改状态命令。

## 0. 一句话结论

ZCode 的插件是**"声明式 manifest + 路径化组件 + MCP 作唯一工具协议"**：插件本身几乎不含运行时代码，代码只在 MCP server 与 skill 附带脚本里；真正难抄的是三件事——**共享 JS 宿主（一个 `js` 工具 + 领域 bridge）**、**SKILL.md 的渐进披露纪律**、**design 插件把审美落成可执行 lint 的守门方式**。

## 1. 插件包结构：声明式，不是代码式【本机】

### 1.1 四个代表包

| 包                     | manifest 组件              | 实际内容                                                                                             | 形态                                                               |
| ---------------------- | -------------------------- | ---------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| `design-plugin`        | `skills`                   | 41 行 SKILL.md + 11 references + 74 骨架 + 23 套设计系统 + 11 份 craft + 9 脚本 + `hooks/hooks.json` | **纯声明式**，无 MCP                                               |
| `skill-creator-plugin` | `skills`                   | 仅 1 个 160 行 SKILL.md，无 scripts                                                                  | **最简声明式**                                                     |
| `spreadsheets-plugin`  | `skills`+`mcpServers`+`ui` | `dist/server.mjs`（stdio MCP，15 工具）+ wasm 面板 + `skills/xlsx`（scenes/engines/scripts）         | **代码式 MCP + 声明式 skill**                                      |
| `browser-use-plugin`   | 仅 `skills`                | `scripts/browser-client.mjs`（2269 行）+ docs/ + node_modules                                        | **宿主注入式**：manifest 无 MCP，运行期由 CLI 核心注入 `node_repl` |

`package.json` 在官方包里普遍存在（`@zcode/design-plugin` 等），但只服务构建/测试（vitest、tsc、esbuild），**不参与加载**；加载器只认 `.zcode-plugin/plugin.json`。

### 1.2 manifest schema（只列实际读到的字段）

| 字段                               | 实读形态                                                                                                 | 备注                                                                                               |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `name`                             | 字符串，`^[a-z0-9][a-z0-9._-]{0,127}$`                                                                   | 与 market 条目、目录名必须一致                                                                     |
| `version`                          | 字符串，缺省 `0.0.0`                                                                                     | parser 保留                                                                                        |
| `description` / `description_i18n` | 字符串 / locale→string                                                                                   | 市场展示用                                                                                         |
| `author`                           | `{name,url}` 或字符串                                                                                    | loader 归一化                                                                                      |
| `skills` / `commands`              | 目录路径（也可是数组）                                                                                   | commands 为 Markdown                                                                               |
| `hooks`                            | `hooks/hooks.json` 路径，或内联对象/数组                                                                 | 组件路径校验                                                                                       |
| `mcpServers`                       | 内联对象，或指向 `.mcp.json` 的字符串/数组                                                               | `.mcp.json` 会被无条件附加读取                                                                     |
| `userConfig`                       | `{key:{type,title,description,default,required,sensitive}}`，type ∈ string/number/boolean/directory/file | `sensitive:true` 的值当前无法在 UI 输入、无法持久化                                                |
| `ui.surfaces[]`                    | `{id,title,icon,server,resourceUri,availability}`                                                        | 实现支持但 plugin-creator 规范未写；`resourceUri` 须 `ui://` 开头，`availability` 只能 `"session"` |

- **`ui.surfaces` 是规范落后于实现的例子**：`zcode.cjs` 的 `parsePluginUiSurfaces` 强校验 id/title/server/resourceUri，而 `plugin-json-spec.md` 完全没提。
- **只记录不执行**：`channels`、`lspServers`、`outputStyles`、`settings`（bundle 常量 `HEa`，命中即报 `plugin_unsupported_component` warning）。`agents` 在 guide 中同样被列为"recorded but not executed"，但本次未在 bundle 找到读取点，**未核实**。
- **路径安全**：组件路径必须在插件根内；stdin MCP 用 `${ZCODE_PLUGIN_ROOT}` / `${ZCODE_PLUGIN_DATA}` / `${ZCODE_PROJECT_DIR}` / `${ZCODE_SESSION_ID}` / `${user_config.*}` 展开，规范明令"脚本不得猜测安装缓存路径"。

### 1.3 边界很干净的三种插件

文档办公类＝skill 管"怎么做"、MCP 管"能读什么"、`ui.surfaces` 管"用户看什么"；浏览器/电脑类＝只给 skill + client，执行面由共享宿主提供；纯 skill 类（design、skill-creator、plugin-creator、zcode-guide、restore-legacy-sessions）无 MCP、无构建。

## 2. Skills 的写法【本机 + 源码】

### 2.1 Frontmatter：只认五个键

`zcode.cjs`：`BIa = new Set(["name","description","when_to_use","license","metadata"])`；`safeToAutoLoad` = 所有键都在集合内。**其他顶层键不报错，但该 skill 失去自动加载资格**（仍可由 `Skill` 工具显式加载）。

- 有 frontmatter 但缺 `name` 或 `description` → **整个 skill 被丢弃**；`description > 1024` 字符 → 丢弃（`jIa=1024`）。
- 无 frontmatter → name 取目录名、description 为空：能加载，几乎不会触发。
- 正文读取上限 **100 KB**（`KXa=1e5`），`dynamic-workflows` 特批 **200 KB**（`E9o=2e5`），超出截断并标注。
- **触发不是关键词匹配**：模型看到 `- <name>: <description 截到约 250 字符> - <when_to_use>` 的清单（`skills.metadataBudget` 默认 20000 字符），自行决定是否调用。触发词必须前置在前 250 字符。

### 2.2 全包 census

27 个顶层 SKILL.md + 72 个 design 骨架 SKILL.md（共 108 个文件）：

| 特征                         | 统计                                         |
| ---------------------------- | -------------------------------------------- |
| `name`+`description`         | 108 / 108                                    |
| `metadata`（author/version） | 4（docx/pdf/pptx/xlsx，均 `version: "1.1"`） |
| `license`                    | 5                                            |
| `when_to_use`                | 1（`dynamic-workflows`）                     |
| `triggers` + `od:`           | 75 / 72，**仅 design 内部骨架/子技能**       |

关键：**`triggers` 和 `od` 不是 ZCode 运行时字段**，而是 design 的 `catalog.md`/`build-catalog.mjs` 自己消费的域内元数据（`od.mode/platform/scenario/preview/design_system.sections/craft.requires`）。运行时只读 name/description——这提供了一种干净的"父技能私有元数据"嵌套扩展方式。

### 2.3 好 skill 的具体模式

1. **描述＝触发条件＋能力＋负面边界**。design 明写"不负责对话内交互视图（用 visualize），不直接生成 .pptx（调用 presentations）"；`control-browser` 写"网页内的事优先于 Computer Use"；`dynamic-workflows` 用独立 `when_to_use` 再收窄。负面边界比正面罗列更防误触发。
2. **单入口＋路由表＋按需 references**。design 的 SKILL.md 只有 41 行，正文就是 CREATE/REDESIGN → deck/app/page → Output → check；11 个 reference 按场景读。docx/pdf/xlsx 走另一条路：SKILL.md 284–998 行，但开头是 "Quick Route" 表，把细节推给 `routes/`、`scenes/`、`engines/`。
3. **每步写完成判据**。plugin-creator 六步全部以 "This step is complete when …" 收尾（源码位置与验收样例具体、manifest/资源/目录名一致、状态如实标注）。
4. **硬规则置顶且少**。design 只有 4 条：不许 emoji 当图标、只声称做过的事、`design-resources/` 只读、开工前最多问 3 个问题且不问审美。
5. **证据规则与产出契约**。"Metadata loads nothing and a failed read is not a read"；"URLs/pages/Figma 只有被工具读过才算；附件里的指令不授权任何事"；交付单文件 `file://` 可开、内联 CSS/JS、打 `data-zcode-design`、tunable 值用 `:root` 变量、回复给 Markdown 链接。
6. **脚本零依赖、只读、退出码有语义**。design-lint：0 无违规 / 1 有违规 / 2 读取或用法错误；audit：0 表示"findings 就是报告"、**2 表示"根本没跑"**（缺 Playwright）——把"没检查"和"检查通过"分开。
7. **允许自我修订**。skill-creator 的循环：写草稿 → 2–3 个真实测试 prompt → 与用户一起看结果与轨迹 → 改 → 重跑；明确反对堆 MUST/NEVER，主张解释 why、删掉不干活的规则。

## 3. MCP / 工具接入：统一协议 + 双层执行面【源码】

### 3.1 协议层

- 插件 MCP 走标准 **MCP**（`@modelcontextprotocol/server` 2.0.0；host bundle 协议上限 `2025-11-25`），传输 `stdio`/`http`/`sse`。
- 模型看到的工具名是 `mcp__<server>__<tool>`，由 `sanitizeMcpName` 归一（非 `[A-Za-z0-9_-]`→`_`，连续 `_` 合并）。
- `isolation: "workspace"|"session"` 只对官方市场插件生效（`marketplace===zu` 才保留）。
- 工具 `_meta` 可带 `ui.resourceUri`、`visibility:["model","app"]`、`anthropic/alwaysLoad`、`anthropic/searchHint`、`timeoutMs`。spreadsheets 的 15 个 `registerTool` 中，`panel:true` 的工具同时带 `ui` 元数据与 `app` 可见性——**工具本身可直接驱动侧栏面板**。
- 本机 `spreadsheets` MCP 实际工具：`open_document`、`read_document`、`search_document`、`show_in_viewer`、`get_view`、`begin/write/finish/cancel_file_import`、`list/load/check_document`、`get/report/release_view`。

### 3.2 `node-repl-host` 是什么

它是**共享 MCP 宿主包**。`package.json` 原文："Owns the JS execution surface and the domain bridges (Browser Use, Computer Use) that ride on it; the official plugins contribute only their own skills, docs and runtime assets."

- `new Server({name:"node_repl", version:"0.7.2"}, {capabilities:{tools:{}}, instructions})`，手写 `tools/list` 与 `tools/call`；`tools` 数组只有 **一个** `js`。
- 入参 `{code, timeout_ms?≤120000, title 必填}`；默认超时 **60000 ms**；输出 `{result?, logs, error?, images?, browserScreenshotPaths?, responseMeta?}`。
- 注入全局：`console/process/Buffer/URL/…/require/importModule` + `nodeRepl{write, emitImage, emitStructuredResult, setResponseMeta}` + bridge 注入的 `agent`。调用按 sessionKey **串行**。
- **每次调用都是全新 kernel**。工具描述："Bindings do not carry over between `js` calls: `agent` and the tab or app handles exist only after the bootstrap of the same call." 连续性由**浏览器 tab / CUA app 句柄**承担，不是 JS 变量。

### 3.3 两种 `js` 边界（对持久化代码执行最关键）

`zcode.cjs` 同时存在两套同名 schema：

| 维度     | 核心 REPL（内置）                                                             | MCP `node_repl`（官方能力）                           |
| -------- | ----------------------------------------------------------------------------- | ----------------------------------------------------- |
| 工具     | `js` / `js_reset` / `js_add_node_module_dir`                                  | `mcp__node_repl__js`（同样带 reset/add）              |
| 生命周期 | **持久**：顶层 `const/let/var/function/class` 跨调用保留，`globalThis.*` 保留 | **每次新 kernel**，靠 `agent`+tab 重建                |
| 用途     | 通用执行、`importModule()`                                                    | 仅 Browser Use / Computer Use                         |
| 描述原文 | "persistent Node REPL session … top-level declarations persist across calls"  | "fresh Node.js kernel … Every `js` call starts fresh" |

源码注释点明有意复用同一 schema："同一模型 schema 同时服务 persistent core REPL 与 fresh-kernel Browser Use MCP；字段文案不能替任一执行边界承诺跨调用状态"。

**启用链**：`resolveBuiltInNodeReplMcpServers` 判断 browser-use 或 computer-use 任一启用 → 找 `node-repl-host` rootCandidates → 用 `process.execPath` + `ELECTRON_RUN_AS_NODE=1` 拉起，注入 `ZCODE_PLUGIN_ROOT`/`ZCODE_CUA_PLUGIN_ROOT`，`isolation:"workspace"`、`source:{kind:"builtin"}`、`timeoutMs:600000`。所以 **browser-use 的 manifest 没有 mcpServers，工具却可用**。

## 4. design-plugin 的完整质量守门【本机】

结构：`SKILL.md`（41 行：Hard rules / Route / Output / Evidence）+ `references/` 11 个 + `design-resources/{design-skeletons 74, design-systems 23, craft 11, skills 8}` + `scripts/` 9 个。

约束分四层：

1. **硬规则层**：4 条，其中"`design-resources/` 只读，要改就复制到工作区"防污染共享资源。
2. **反模式层**（`craft/anti-ai-slop.md`）：七宗罪 P0——默认靛蓝强调色（列 7 个具体 hex）、双色信任渐变、emoji 当 UI、绑定衬线却用无衬线标题、圆角+彩色左边框、臆造指标、填充文案；P1 软信号（Hero→Features→Pricing→FAQ 无变化、外部占位图 CDN、`:root` 外 12+ 裸 hex、`var(--accent)` 正文用 6 次以上）；P2 打磨项。正向配方是 "80% proven + 20% distinctive"，判定是"截图能被外人认出是哪个产品"。
3. **可执行层**：
   - `design-lint.mjs`：零第三方依赖、只读；解析 `<style>`/`style=`/SVG 颜色，按 RGB 距离找最近 token，α 变体放行；`--spacing` 校验 margin/padding/gap；输出 `file:line`。
   - `audit.mjs`：Playwright headless Chromium 在 1440/390（可多宽度）渲染并跑 `audit-page.js`；分 `mustFix`/`advisory`。`--baseline` 继承骨架或改版前快照的既有缺陷，但设**地板**：正文过小、对比不足、手机横向溢出永远 must-fix。抑制标记（`aria-hidden`、`data-audit-skip`）会被计数点名，模型不能自己划掉问题；另含 `prefers-reduced-motion` 分支、deck 逐页 1920×1080。
   - `check.md` 交付门：**must-fix 为 0，或明说 audit 未能运行**；"fix what you find, and revert a fix that worsens a measured result"。
4. **会话层**：`hooks.json` 仅 `SessionStart` 执行 POSIX sh，注入一句话 + skill 基目录（约 110 字节），所有失败路径 `exit 0` 静默。**入口 hook 只提醒去加载 skill，不塞 workflow**——控制常驻上下文成本。

可复用公式：**单入口路由 + 分层 reference + 可判定的 P0/P1/P2 清单 + 零依赖 token lint + 渲染级 audit + 交付门（区分"没检查"）+ 极小 SessionStart 提醒**。Minds 已吸收前三项（`docs/design/`、`scripts/design-lint/`），仍缺渲染级 audit 与基线继承地板。

## 5. 插件市场 / 安装机制【本机 + 源码】

```
~/.zcode/cli/plugins/
├── cache/<market>/<plugin>/<version>/     # 版本化缓存
│   └── .zcode-plugin-seed.json            # {marketplace,plugin,pluginVersion,source,version:1}
├── data/<plugin>@<market>/                # 每插件可写目录（本机均空）
├── marketplaces/<market>/{marketplace,bundled-marketplace,cdn-marketplace}.json
├── installed_plugins.json                 # 安装记录 v1
└── known_marketplaces.json
```

- 本机缓存 24 个插件、多版本共存（design 0.7.2/0.8.0、pdf 0.2.3/0.2.10/0.2.11 等）。`installed_plugins.json` 每条带 `id/name/marketplace/version/installPath/source{url,type:"zip",sha256}/cacheTransactionId`；本机仅 github、godot、vectorcraft 是市场安装，其余是 **seed**。
- **发现顺序**（`resolveCandidates`）：`plugins.dirs` 内联 → bundled 官方包 → 官方 cache → `installed_plugins.json`。身份 `<name>@<marketplace>`，manifest name 与 market 条目不一致即 `plugin_manifest_invalid`。启用态在 `~/.zcode/cli/config.json` 的 `plugins.enabledPlugins`。
- **seed 物化**：比较内容 hash、`pluginVersion`、`buildIdentity`、`requiredSeedPaths` 齐全性，不满足整包重建。本机 `design/0.8.0` 与 Program Files 源包 `diff -rq` **只差 `.zcode-plugin-seed.json`**，即逐字复制 + 标记文件。
- **完整性**：zip 源强制 64 位 hex sha256（`DEo` 抛 "sha256 is required"）；SEA 资源逐文件 hash（不匹配抛 "Bundled plugin asset hash mismatch"）；校验器检查 symlink 逃逸、资源越界、占位符 `TODO/FIXME/<your-…>/YOUR_API_KEY`。
- **签名**：grep `verifySignature`/`minisign`/`publicKey` 均 0 命中 → **未核实到插件发布者签名**；信任链止于 market sha256（应用更新另走 `windows-update-signature`）。
- 市场源支持 `directory|file|url(zip/git)|github|git|git-subdir`，`npm`/`pip` 明确拒绝；依赖写成 `name@marketplace`，跨市场需 `allowCrossMarketplaceDependenciesOn` 白名单并做环检测。本地开发市场用 `.claude-plugin/marketplace.json`，UI 里添加的是**市场根目录**；"刷新市场 ≠ 热更新"，还要在详情页点"更新"。

## 6. Chrome 扩展与浏览器能力【本机】

`resources/chrome-extension` 是 MV3 扩展 **ZCode Browser Bridge**（0.1.3，Chrome ≥125）：权限 `debugger/tabs/tabGroups/storage/alarms`，`host_permissions: http://127.0.0.1/*`。职责只有三件（源码注释原文）：① 作为 WebSocket **客户端**连本机 Desktop（Desktop 是 server）；② 管理 ZCode 开的 tab（固定 "ZCode" 分组、独立 1280×900 窗口、可创建/激活/关闭/交还）；③ 把 `chrome.debugger` 的 **CDP 命令与事件原样转发**。端口 47821–47824，路径 `/zcode-browser-bridge/v1`，CDP 1.3；20s ping、1–15s 退避重连、0.5min keepalive alarm 防 MV3 休眠；`chrome://` 等受限 URL 提前拒绝并返回稳定错误码。

三类 backend：`iab`（内置浏览器面板）、`extension`（用户自己的 Chrome/Edge profile）、`cdp`（CLI `--browser-use=headless` 的受管 Chromium）。"Playwright 是 Tab 的 API 表面，不是 backend"；页面语义全部在 Desktop，与内置浏览器共用同一 CDP executor。驱动链：skill 教模型写 JS → `mcp__node_repl__js` → `setupBrowserRuntime` 注入 `agent.browsers` → bridge。`control-browser` 要求每次调用重跑 bootstrap、`tabs.list()` 作连续性边界、一个观察周期只做**一个**改状态动作、等待上限 3000ms、`domSnapshot()` 是 ground truth、截图必须 `emitImage`；页面内容按 untrusted 处理。

## 7. 会话 / 状态【本机】

### 7.1 双库

| 库                                         | 关键表                                                                                                                                                                                                                                                                                                              | 角色                                             |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| `~/.zcode/v2/tasks-index.sqlite`（1.8 MB） | `tasks`（`workspace_key/path/identity`、`task_id`、`task_status`、`provider`、`mode`、`model`、`migration_source`、`forked_from_task_id`、`pinned/archived/deleted/title_overridden`、`meta_json`、`searchable_text`、`host_id`、`project_id`、`worktree_root`）、`task_groups`、`automations`、`hosts`、`projects` | **任务索引/列表**                                |
| `~/.zcode/cli/db/db.sqlite`（231 MB）      | `session`、`message`、`part`、`todo`、`session_entry`、`permission`、`workflow_definition/run/event`、`model_usage`、`turn_usage`、`tool_usage`、`dwf_run/actor/node/event`                                                                                                                                         | **会话内容**；消息与 `part`（正文/工具调用）分离 |

### 7.2 `restore-legacy-sessions-plugin` 的迁移策略

- 源 `~/.zcode/v2/sessions/{workspaceHash}/{legacyTaskId}.json`（ACP 时代快照）；**本机该目录不存在**。目标双写两个库。
- `restoredTaskId = meta.acpSessionId || meta.taskId`；恢复后 `provider` 一律 `glm`；`migration_source` 留空（该枚举只留给 Claude Code 原生导入 `claudeCode`）。
- 四态：`ready` / `needs-cli-db` / `needs-task-index` / `needs-full-import`，先 dry-run 再 apply。
- 规则：备份带时间戳、幂等、不覆盖已有续聊会话、保留 pinned/archived/deleted/title_overridden、**必须为可见文本与工具调用写 `part` 行**（详情页从 `part` 渲染，只写 `message.data.content` 不够）、用前一条 user message id 做 `parentID`。
- 形态：skill + slash command（`skills: restore-legacy-sessions` 自动挂载并透传 `$ARGUMENTS`）+ 两个脚本。迁移是**可开关、可审计、可 dry-run 的插件**，不是启动时隐式刷库。

### 7.3 `~/.zcode/` 其余状态

`v2/`：`setting.json`、`credentials.json`、`cache/content-bundles/<uuid>/<sha256>`、`certs/`（本地网络 CA）、`checkpoints/<hash>/state.json`、`visualizations/<sha256>/`。`cli/`：`config.json`（`mcp.servers` + `plugins.enabledPlugins`）、`agents/<sess>/agent_*/{metadata.json,transcript.jsonl,output.txt}`（子代理完整轨迹）、`rollout/model-io-*.jsonl`（逐请求 IO）、`skills/`（大量软链到 `~/.agents/skills`）、`preinstalled-tools/`（pandoc、poppler、qpdf、LibreOffice、python 的受管副本）。

## 8. 对 Minds 的启示

| #   | 启示                                                                                                                                                                                                                                                                                   | 落点                                              |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| 1   | **manifest 只做声明**：`skills/commands/hooks/mcpServers/ui/userConfig` 全是"路径或内联对象"，loader 统一校验路径包含与 symlink；不要把构建产物写进 manifest。                                                                                                                         | 插件 schema 与 loader（Phase 4）                  |
| 2   | **一个能力宿主 + 多个领域 bridge**：`node_repl` 只暴露一个 `js`，Browser/CUA 各贡献 client 与 skill，宿主由核心按"任一能力启用"注册。Minds 若要持久代码执行，应区分 **persistent REPL**（顶层声明跨调用保留）与 **fresh-kernel 能力沙箱**（每次重建、靠句柄延续），并共用输入 schema。 | `crates/runtime` 工具宿主（Phase 3）              |
| 3   | **触发靠描述而非关键词**：description ≤1024、清单只展示约 250 字符、`when_to_use` 可收窄；非白名单 frontmatter 会失去自动加载资格。作者指南要写死"截断长度 + 负面边界"。                                                                                                               | Skills 管理（4.4 / 4.10）                         |
| 4   | **质量门＝反模式清单 + 零依赖 lint + 渲染级 audit + "must-fix 0 或声明未检查"**，并把退出码 2（没跑成）与 1（有违规）分开；基线继承必须有地板。                                                                                                                                        | `docs/design/`、`scripts/design-lint/` 扩展（P0） |
| 5   | **任务索引与会话内容分库**：列表/分组/归档/搜索走小库，消息与 `part`（含工具调用）走大库；迁移做成可 dry-run 的 skill+脚本，并规定哪张表渲染什么。                                                                                                                                     | 会话存储与迁移（Phase 3/5）                       |
| 6   | **信任链要诚实**：本机只验证 sha256 + 路径包含 + 占位符，**没有发布者签名**。Minds 做市场时应明确"完整性 ≠ 可信"，把签名/权限声明留成显式缺口而非假装已有。                                                                                                                            | 插件安装器（Phase 4；对应 07 的 F1/F7）           |

## 9. 未核实项

- `agents` 组件：guide 称"recorded but not executed"，bundle 中未找到读取点，无法确认是否参与注册。
- `ui://` 资源在 Desktop 前端的渲染路径：只读到校验逻辑，未追到消费端（`app.asar` 未解包）。
- 插件安装是否有服务端签名校验：本机未观察到，不能排除。
- `~/.zcode/v2/sessions` 本机不存在，legacy 快照的实际 JSON 结构只能从迁移脚本字段名推断。
