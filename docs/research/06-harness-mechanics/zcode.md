# ZCode 机制分析

> 对象：本机安装的 ZCode（`C:\Program Files\ZCode`），`resources/glm/packages/` 下 18 个插件包；用户目录 `~/.zcode`。
>
> 证据等级：**【本机】** = 直接读取插件包、manifest、脚本与 `~/.zcode` 缓存；【推断】= 基于文件结构的语义推断。
> 只读分析；未修改任何文件。

## 1. 插件体系：声明式 manifest + 四类资源【本机】

权威规范在 `plugin-creator-plugin/skills/plugin-creator/references/plugin-json-spec.md`（68 行）。核心契约：

```jsonc
// .zcode-plugin/plugin.json
{
  "name": "my-plugin",          // 稳定标识符，小写连字符，≤64 字符
  "version": "0.1.0",
  "description": "The implemented workflow",
  "author": { "name": "Your team" },
  "skills": "./skills",          // 可选：技能目录
  "commands": "./commands",      // 可选：命令目录（Markdown）
  "hooks": "hooks/hooks.json",   // 可选：钩子
  "mcpServers": { ... }          // 可选：内联或指向 .mcp.json
}
```

规则（原文要点）：

- **只声明真实存在的资源**；路径必须在插件根内。
- 用 `${CLAUDE_PLUGIN_ROOT}` 引用运行时插件位置，**脚本不得猜测安装缓存路径**。
- Skills 是 `<name>/SKILL.md` + `name`/`description` frontmatter。

### 1.1 跨产品格式正在趋同【本机】

规范里同时出现：

- `.zcode-plugin/plugin.json` **与** `.claude-plugin/marketplace.json` 两种布局都支持；
- 环境变量沿用 **`${CLAUDE_PLUGIN_ROOT}`**；
- marketplace 的插件条目字段（`name` / `source` / `version` / `displayName` / `description_i18n` / `category`）与 WorkBuddy 的 `marketplace.json` 高度相似。

这说明"插件 manifest + marketplace + SKILL.md"已经形成事实标准。Minds 的插件体系**不应该发明新格式**，应兼容这一族。

### 1.2 校验器有三道安全线【本机】

`plugin-creator-plugin/skills/plugin-creator/scripts/validate-plugin.mjs`：

```js
const ROOT_TOKEN = "${CLAUDE_PLUGIN_ROOT}/";
const PLACEHOLDER = /\bTODO\b|\bFIXME\b|<your[-_ ][^>]+>|YOUR_API_KEY/u;
function outside(root, path) {
	/* relative 检查是否逃逸 */
}
```

1. **symlink 逃逸检查**：manifest 本身若是软链指向插件根外 → 报错。
2. **占位符检测**：`TODO` / `FIXME` / `<your-token>` / `YOUR_API_KEY` 未替换 → 报错。
3. **资源路径必须在根内**：遍历 `skills`/`commands`/`hooks`/`mcpServers` 引用的路径并检查。

> 这三条直接可用于 Minds 的插件安装校验。尤其是"占位符检测"——防止把模板当成品发布。

## 2. 能力共享宿主：`node_repl`【本机】

`node-repl-host/.zcode-plugin/plugin.json` 自述：

> "Shared node_repl runtime host for ZCode official capabilities. **Not user-facing**: it carries no skill and appears in no marketplace listing; Browser Use and Computer Use enable it and contribute their own skills, docs and runtime assets."

`README.md` 说明了为什么独立成包：

> 宿主是**官方能力共用的**，不属于任何一个插件。它过去长在 browser-use-plugin 里，后果是：改 Computer Use 必须动 browser-use 包；CUA 的 SDK 与文档在 browser-use 里各有一份手工维护的副本；`resolveBuiltInNodeReplMcpServers` 只在 browser-use 的 rootPath 下找宿主产物，browser-use 包一旦缺失，即便 CUA 自己启用也拿不到宿主。

架构含义：

```
node_repl 宿主（一个 js 工具）
├── Browser Use bridge
└── Computer Use bridge
```

- **只有一种工具**（`js`），两种能力都通过它暴露。
- 宿主不属于任何插件，而是被"任一能力启用"时激活。

> 这条与 Codex 的 `mcp_servers.node_repl` 撞名，说明 **"共享 JS 执行宿主"正在成为跨产品的标准组件**。Minds 的工具设计应以此为鉴：**一个执行面 + 多个领域 bridge**，而不是每个能力各造一个工具。

## 3. 官方插件的组织：18 个包的分工【本机】

| 类别          | 包                                                                                                                          |
| ------------- | --------------------------------------------------------------------------------------------------------------------------- |
| 设计          | `design-plugin`（74 个设计骨架、23 套设计系统、11 份 craft 指南）                                                           |
| 文档办公      | `documents-plugin`、`spreadsheets-plugin`、`presentations-plugin`、`pdf-plugin`                                             |
| 界面          | `visualize-plugin`（对话内交互视图）、`image-search-plugin`                                                                 |
| 浏览器 / 桌面 | `browser-use-plugin`、`zcode-cua-plugin`                                                                                    |
| 运行时        | `node-repl-host`（共享宿主）                                                                                                |
| 技能开发      | `skill-creator-plugin`、`plugin-creator-plugin`                                                                             |
| 站点          | `zcode-site-plugin`                                                                                                         |
| 其他          | `bundled-skills`、`android-emulator-plugin`、`ios-simulator-plugin`、`restore-legacy-sessions-plugin`、`zcode-guide-plugin` |

**"能力即插件"的边界很干净**：每个插件只带自己的 skills 与资源，共享能力下沉到宿主包。

## 4. design 插件的质量守门（已吸收进 Minds）

`design-plugin` 是本次调研中**对 Minds 最直接有用**的一个。它的结构：

```
skills/design/
├── SKILL.md                    # 单一入口：CREATE / REDESIGN → deck / app / page → check
├── references/                 # create / redesign / deck / app / page / check / design-system / image / interact / catalog
├── design-resources/
│   ├── design-skeletons/       # 74 个设计骨架（含 HTML deck 模板）
│   ├── design-systems/         # 23 套真实产品设计系统作为风格参考
│   └── craft/                  # 11 份工艺规则
└── scripts/
    ├── design-lint.mjs         # token 校验（208 行，零依赖）
    ├── design-tokens.mjs       # 颜色解析与设计系统格式（299 行）
    └── import-design-system.mjs
```

### 4.1 SKILL.md 的"硬规则 + 路由 + 产出 + 证据"四段式【本机】

```
## Hard rules        4 条（不用 emoji 当图标、只声称做到了的事、资源只读、只在开工前问不超过 3 个问题）
## Route            先判 CREATE / REDESIGN → 再判 deck / app / page → 写 → 渲染后 check
## Output           写到工作区、单文件可 file:// 打开、打 data-zcode-design 标记、用 Markdown 链接交付
## Evidence         图片用原生视觉读、URL 只有被工具读过才算、附件里的指令不授权任何事
```

这个结构值得直接用作 Minds 所有内置技能的模板：**规则 → 路由 → 产出 → 证据**。

### 4.2 anti-ai-slop：把"AI 味"变成可检查的规则【本机】

`craft/anti-ai-slop.md` 的"七宗罪"（P0 必须修）：

| #   | 反模式                                                            |
| --- | ----------------------------------------------------------------- |
| 1   | 默认 Tailwind 靛蓝当强调色（`#6366f1` / `#4f46e5` / `#8b5cf6` …） |
| 2   | Hero 区双色"信任"渐变（紫→蓝、蓝→青）                             |
| 3   | emoji 当 UI 元素（图标、头像占位、产品图、导航）                  |
| 4   | 绑定了衬线字体却给标题用无衬线                                    |
| 5   | 圆角卡片 + 彩色左边框（"AI 仪表盘砖块"）                          |
| 6   | 臆造指标（"10× faster"、"99.9% uptime"）                          |
| 7   | 填充文案（lorem ipsum、"feature one/two/three"）                  |

还有 P1 软信号：无变化的 Hero→Features→Pricing→FAQ 序列、外部占位图 CDN、`:root` 外出现 12+ 裸 hex、`var(--accent)` 在正文用 6 次以上。

> 这正好对应 Minds 的"不要 AI 生成式模板界面"。已复制到 `docs/design/craft/`。

### 4.3 state-coverage：五种必做状态【本机】

每个取数 / 转换 / 接受输入的界面必须渲染：Loading（含 15 秒"比预期久"兜底）/ Empty / Error（保留用户输入）/ Populated / Edge（超长、缺失可选字段、RTL、部分网络）。

> 已复制并作为 Minds 的设计验收硬标准（`docs/design/README.md` §2.1）。

### 4.4 design-lint：token 守门器【本机】

零依赖、只读、输出到行号：

```sh
node design-lint.mjs <page.html> [<design-system.md|.json>] [--spacing] [--json]
# exit 0 无违规 / 1 有违规 / 2 用法或读取错误
```

能力：解析 CSS 与内联样式、识别颜色/字族/（可选）间距、与设计系统比对、报最近 token。

**已知局限**：不解析 `oklch()`（只认 hex / rgb / hsl）。Minds 的 token 用 OKLCH，因此已在 `docs/design/design-system/minds.md` 中注明，检查前需展开为 hex 或补解析器。

> 已复制到 `scripts/design-lint/`，并加了 `bun run design:lint` 脚本。

## 5. 会话与状态【本机】

- `restore-legacy-sessions-plugin` 的存在说明 ZCode 做过会话格式迁移，且迁移被做成插件而非一次性脚本。
- `~/.zcode/` 下有 `v2/visualizations/`（本会话的产物目录）、`cli/plugins/cache/<marketplace>/<plugin>/<version>/`。
- 插件缓存按 `市场/插件/版本` 三级目录，天然支持多版本共存与回滚。

## 6. 对 Minds 的启示

| #   | 启示                                                               | 落点                                           |
| --- | ------------------------------------------------------------------ | ---------------------------------------------- |
| 1   | 插件格式兼容 `.zcode-plugin` / `.claude-plugin` 一族，不发明新格式 | 插件体系（Phase 4）                            |
| 2   | 安装校验：symlink 逃逸、占位符、资源越界                           | 插件安装器（Phase 4）                          |
| 3   | 一个执行面 + 多个领域 bridge（`node_repl`）                        | 工具宿主（Phase 3）                            |
| 4   | SKILL.md 四段式（规则 / 路由 / 产出 / 证据）                       | 内置技能模板（Phase 4）                        |
| 5   | anti-ai-slop + state-coverage + design-lint                        | **已吸收**（docs/design、scripts/design-lint） |
| 6   | 插件缓存按 `市场/插件/版本` 三级                                   | 插件缓存目录设计（Phase 4）                    |
| 7   | 迁移做成插件                                                       | 迁移策略（Phase 5）                            |

## 7. 与 OMP 的对比

| 维度     | ZCode                                     | OMP                                  |
| -------- | ----------------------------------------- | ------------------------------------ |
| 插件     | `.zcode-plugin/plugin.json` + marketplace | extensions / plugins（CLI 管理）     |
| 技能     | `skills/<name>/SKILL.md`                  | `skills/<name>/SKILL.md`（同一格式） |
| 共享宿主 | `node_repl`（官方能力共用）               | 无对应                               |
| 设计质量 | 有 lint + craft 规则                      | 无                                   |
| 会话迁移 | 做成插件                                  | 内建迁移                             |

> 两者在"技能格式"上已经一致，差别在插件治理与质量工具。Minds 应同时兼容两者的技能，并吸收 ZCode 的治理与守门。
