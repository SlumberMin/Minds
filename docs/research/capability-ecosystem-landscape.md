# 能力生态调研：候选能力与发现来源（截至 2026-12-11）

- 日期：2026-12-11
- 方法：GitHub REST API（stars、`pushed_at`、最新 release、license）与各项目 README / 官方文档原文，均于 2026-12-11 抓取。未能从一手来源确认的内容标【待核实】。
- 关联：[capability-ecosystem-audit.md](capability-ecosystem-audit.md)、ADR-0030。

## 0. 原则：发现来源 ≠ 安装来源

| 角色     | 含义                                    | 本文中的例子                                   |
| -------- | --------------------------------------- | ---------------------------------------------- |
| 发现来源 | 告诉 MINDS “有什么”，只提供元数据与排名 | MCP Registry、skills.sh                        |
| 安装来源 | 真正提供代码 / 端点 / 安装包的地方      | npm 包、GitHub 仓库、官方下载页、远程 MCP 端点 |

MINDS 的信任判断必须落在**安装来源**上：发现来源的排名或“已收录”不等于安全或官方。

## 1. 热度与维护总表（GitHub API，2026-12-11）

| 项目                               | Stars   | 最近推送   | 最新 release                | 发布日期   | License     | Open issues |
| ---------------------------------- | ------- | ---------- | --------------------------- | ---------- | ----------- | ----------- |
| citrolabs/ego-lite                 | 27,453  | 2026-12-11 | v2.3.0                      | 2026-12-08 | MIT         | 367         |
| upstash/context7                   | 66,251  | 2026-12-11 | @upstash/context7-mcp@4.9.9 | 2026-12-10 | MIT         | 107         |
| obra/superpowers                   | 336,314 | 2026-12-11 | v7.0.2                      | 2026-11-03 | MIT         | 233         |
| microsoft/playwright-mcp           | 40,906  | 2026-12-10 | v0.0.87                     | 2026-12-10 | Apache-2.0  | 1           |
| ChromeDevTools/chrome-devtools-mcp | 63,369  | 2026-12-11 | chrome-devtools-mcp-v1.16.0 | 2026-12-09 | Apache-2.0  | 0           |
| yamadashy/repomix                  | 29,823  | 2026-12-06 | v1.19.0                     | 2026-11-08 | MIT         | 186         |
| github/github-mcp-server           | 35,177  | 2026-12-11 | v2.3.0                      | 2026-11-24 | MIT         | 521         |
| modelcontextprotocol/registry      | 7,557   | 2026-12-11 | v1.8.26                     | 2026-12-11 | NOASSERTION | 153         |
| vercel-labs/skills（skills CLI）   | 43,223  | 2026-12-11 | v1.10.1                     | 2026-12-04 | MIT         | 794         |

注：所有项目均未归档（`archived: false`）。AnySearch 为闭源托管服务，无对应仓库【待核实：是否有公开仓库】。

## 2. ego(lite)

| 维度          | 结论                                                                                                                                                                       |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 是什么        | 人与 Agent 共用的浏览器，通过 `ego-browser` Skill 暴露页内 JavaScript 工具（snapshot、fill、click、wait、navigate、capture）                                               |
| 热度/维护     | 27k stars，12-08 发布 v2.3.0，当日仍有推送                                                                                                                                 |
| 信任          | 仓库 MIT；**浏览器本体是单独的免费下载，非仓库内容**，闭源程度【待核实】                                                                                                   |
| 安装方式      | ① 官方 `.exe` 安装包（`cdn.ego.app`），安装时向本机所有 Agent 的 skills 目录写入 `ego-browser`；② `npx skills add citrolabs/ego-lite` 只装 Skill，首次使用时再引导装浏览器 |
| Windows       | README 写明支持 macOS 与 Windows，Linux 在路线图；**README 中未出现 beta 字样，Windows 是否仍为 beta【待核实】**                                                           |
| 密钥/费用     | 免费，无 API Key                                                                                                                                                           |
| 权限风险      | 高：可迁移 Chrome 的登录态、cookie、扩展；Agent 可在已登录站点操作。数据留在本机，产品会收集“少量产品信号”                                                                 |
| 真实价值      | 登录态网站、动态页面、网页研究；官方自测 Real-World Bench 宣称快 47–63%（自家基准，需独立验证）                                                                            |
| 与 MINDS 重叠 | 与 `crates/host-tools/web.rs` 的网页抓取部分重叠；后者无浏览器、无登录态                                                                                                   |
| 接入建议      | 只走“打开官方下载页 + 用户自行安装”，**不要**让 MINDS 执行安装包；安装器会写所有 Agent 的 skills 目录，需在 UI 说明                                                        |

## 3. AnySearch MCP

| 维度          | 结论                                                                                                                                                                                                                       |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 端点          | 托管 Streamable HTTP：`https://api.anysearch.com/mcp`（官方文档已核实）                                                                                                                                                    |
| 工具          | 文档写“4 available tools”：网页/垂直搜索、发现垂直领域、1–5 条并行批量搜索、网页转 Markdown；名称 `search` / `get_sub_domains` / `batch_search` / `extract` 与 MINDS 内置清单一致【待核实：精确工具名需一次 `tools/list`】 |
| 认证          | API Key 可选；匿名可用但“限流更低”；所有示例都要求保留 header `X-Anysearch-Client: mcp/1.0.0`；有 Key 时 `Authorization: Bearer ${ANYSEARCH_API_KEY}`                                                                      |
| 匿名限额      | 文档只说“Your account or the actual response determines rates and quotas”，**未给出匿名具体数值【待核实】**；匿名额度耗尽会提示提供 API Key                                                                                |
| 付费档        | 定价页：Free “Up to 10 QPS”、Pro “Up to 20 QPS”、Enterprise 按 Key 配置（此为带 Key 的档位，非匿名）                                                                                                                       |
| 官方客户端    | 文档列出 Cursor、Claude Code、VS Code、OpenCode、Cline、Codex、Antigravity、**OMP (Oh My Pi)** 等配置                                                                                                                      |
| 隐私声明      | 营销页称 “No Tracking / No Telemetry / No Logging”、不存储查询——自我声明，无第三方审计【待核实】                                                                                                                           |
| Windows       | 远程服务，无本地进程，天然兼容                                                                                                                                                                                             |
| 权限风险      | 低：只读搜索；风险在于查询内容外发到第三方                                                                                                                                                                                 |
| 与 MINDS 重叠 | 与 host-tools 的 web fetch 部分重叠（`extract`）；搜索能力 MINDS 没有                                                                                                                                                      |
| 接入建议      | 首个零安装能力，适合首启向导默认推荐；补上 `X-Anysearch-Client` header                                                                                                                                                     |

## 4. Context7

| 维度          | 结论                                                                                                                            |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| 是什么        | 按版本提供第三方库最新文档                                                                                                      |
| 热度/维护     | 66k stars，12-10 发布 `@upstash/context7-mcp@4.9.9`                                                                             |
| 端点          | `https://mcp.context7.com/mcp`；API Key 经 `Authorization` header 传递                                                          |
| 工具          | MCP：`resolve-library-id`、`query-docs`。**MINDS `catalog.rs` 里写的 `get-library-docs` 已过时，需改**                          |
| 认证/费用     | README：“API Key Recommended”，免费 Key 提升限额；`npx ctx7 setup` 走 OAuth 生成 Key 并安装 Skill。匿名是否可用及限额【待核实】 |
| 安装方式      | ① 远程 MCP；② CLI + Skill 模式（`ctx7 library` / `ctx7 docs`，无需 MCP）；`npx ctx7 remove` 可卸载                              |
| Windows       | 远程模式无本地依赖；CLI 模式需 Node                                                                                             |
| 权限风险      | 低：只读文档；查询内容（含库名、问题）外发                                                                                      |
| 与 MINDS 重叠 | 与 repo-map 互补（外部库 vs 项目内部）                                                                                          |
| 接入建议      | 远程 MCP 优先；OAuth 流程不由 MINDS 代办，引导用户在官方页面获取 Key 后存入密钥库                                               |

## 5. obra/superpowers

| 维度          | 结论                                                                                                                                      |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| 是什么        | 面向编码 Agent 的 Skill 框架与开发方法论（TDD、计划、子代理审查等）                                                                       |
| 热度/维护     | 336k stars，v7.0.2（2026-11-03），持续推送                                                                                                |
| License       | MIT                                                                                                                                       |
| 安装方式      | 以各 Agent 的插件 / Skill 目录安装【待核实：对 OMP 的具体安装命令】                                                                       |
| Windows       | 纯 Markdown Skill 为主；附带脚本的 Windows 兼容性【待核实】                                                                               |
| 密钥/费用     | 无                                                                                                                                        |
| 权限风险      | 中：Skill 文本直接塑造 Agent 行为，可能与 MINDS 的 L4 任务契约冲突                                                                        |
| 注意          | skills.sh 排行榜上有大量 `*/superpowers` 同名仓库（如 `101-skills/superpowers`、`magentosh/superpowers`），**与 obra 无关**，存在仿冒风险 |
| 与 MINDS 重叠 | 与 `crates/intelligence-policy`（L4）和验证门（ADR-0020）的方法论高度重叠                                                                 |
| 接入建议      | 不默认安装；作为可选 Skill 包，安装前提示与内置策略的重叠                                                                                 |

## 6. microsoft/playwright-mcp

| 维度          | 结论                                                                 |
| ------------- | -------------------------------------------------------------------- |
| 热度/维护     | 40.9k stars，v0.0.87（2026-12-10），open issues 仅 1                 |
| License       | Apache-2.0                                                           |
| 安装方式      | stdio：`npx @playwright/mcp@latest`                                  |
| Windows       | 需 Node；浏览器二进制首次下载；进程树回收问题见审计 §13              |
| 密钥/费用     | 无                                                                   |
| 权限风险      | 中高：可导航任意站点、填表、截图；默认独立 profile                   |
| 真实价值      | 可复现的自动化与 E2E 验证                                            |
| 与 MINDS 重叠 | 与 ego(lite) 定位不同（自动化 vs 共享登录态浏览）                    |
| 接入建议      | 作为“开发者”类能力；MINDS 当前发现路径不传 args，必须先修（审计 §4） |

## 7. ChromeDevTools/chrome-devtools-mcp

| 维度      | 结论                                                                                         |
| --------- | -------------------------------------------------------------------------------------------- |
| 热度/维护 | 63.4k stars，v1.16.0（2026-12-09），open issues 0                                            |
| License   | Apache-2.0                                                                                   |
| 安装方式  | stdio：`npx -y chrome-devtools-mcp@latest`                                                   |
| 遥测      | **Google 默认收集使用统计**（工具成功率、延迟、环境信息），可用 `--no-usage-statistics` 关闭 |
| Windows   | 需 Node 与本机 Chrome【待核实：Windows 下 Chrome 路径探测细节】                              |
| 权限风险  | 中高：可读取页面、网络请求、控制台，可能接触已登录会话                                       |
| 真实价值  | 前端性能与调试（trace、网络、控制台）                                                        |
| 接入建议  | 若提供，MINDS 默认追加 `--no-usage-statistics` 并在 UI 说明                                  |

## 8. yamadashy/repomix

| 维度          | 结论                                                         |
| ------------- | ------------------------------------------------------------ |
| 热度/维护     | 29.8k stars，v1.19.0（2026-11-08）                           |
| License       | MIT                                                          |
| 安装方式      | `npx -y repomix --mcp`；另有 `--sandbox` 模式                |
| 安全          | 内置 Secretlint，排除匹配凭据格式的文件                      |
| 权限风险      | 中：会把整仓内容打包输出，可能把私有代码送进上下文或外部模型 |
| 与 MINDS 重叠 | 与 `crates/repo-map` 目标重叠（见审计 §14）                  |
| 接入建议      | 不默认提供；仅作为“导出仓库给外部模型”的可选工具             |

## 9. github/github-mcp-server

| 维度          | 结论                                                                                               |
| ------------- | -------------------------------------------------------------------------------------------------- |
| 热度/维护     | 35.2k stars，v2.3.0（2026-11-24），open issues 521                                                 |
| License       | MIT                                                                                                |
| 端点          | 远程 `https://api.githubcopilot.com/mcp/`（另有 `/mcp/insiders`）；也可本地运行（Docker / 二进制） |
| 认证          | OAuth 或 GitHub PAT。README：每个宿主需自行配置 GitHub App / OAuth App 才能走 OAuth；PAT 方式通用  |
| 权限控制      | 支持 toolsets 选择与只读模式【待核实：只读开关的精确 header / 参数名】                             |
| Windows       | 远程模式无本地依赖；本地模式需 Docker 或下载二进制                                                 |
| 权限风险      | 高：可写 issue、PR、仓库内容；PAT 权限范围决定爆炸半径                                             |
| 与 MINDS 重叠 | 与 `crates/git`（本地 git）互补；远程协作功能 MINDS 没有                                           |
| 接入建议      | 默认只读 toolsets + 细粒度 PAT；PAT 存密钥库；写操作在 `decide` 中强制 Ask                         |

## 10. 发现来源

### 10.1 MCP Registry

| 维度   | 结论                                                                                                                                                   |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 是什么 | 社区驱动的 MCP 服务器注册服务，**只存元数据**（名称、描述、版本、`remotes` / packages），不托管代码                                                    |
| API    | `GET https://registry.modelcontextprotocol.io/v0/servers?limit=N` 可匿名访问（已实测返回 JSON）                                                        |
| 元数据 | 条目带 `$schema`（`.../schemas/2025-12-11/server.schema.json`）与 `_meta.io.modelcontextprotocol.registry/official` 的 status / publishedAt / isLatest |
| 维护   | 仓库 7.5k stars，v1.8.26 当日发布                                                                                                                      |
| 信任   | 收录不代表审核；命名空间按域名/GitHub 账户验证的具体规则【待核实】                                                                                     |
| 状态   | 是否已脱离 preview【待核实】                                                                                                                           |
| 用法   | 适合作为 MINDS 能力中心的“搜索”数据源；安装时仍以条目指向的 npm 包 / 远程端点为准                                                                      |

### 10.2 skills.sh

| 维度   | 结论                                                                                                                        |
| ------ | --------------------------------------------------------------------------------------------------------------------------- |
| 是什么 | Agent Skill 排行榜与目录，配套 CLI `npx skills add <owner/repo>`（vercel-labs/skills）                                      |
| 规模   | 首页显示 All Time 1,792,423（安装计数口径）【待核实：收录 Skill 数】                                                        |
| 支持   | 列出 Claude Code、Cursor、Codex、Copilot、Gemini、Goose、OpenCode、Zed 等；**未列出 OMP**【待核实：OMP 能否读取其安装目录】 |
| 信任   | 以安装量排名，不做内容审查；榜单上大量同名 `*/superpowers` 仓库，仿冒风险明显                                               |
| 用法   | 仅作发现来源；安装源是对应 GitHub 仓库，MINDS 需展示 owner/repo 与 `SKILL.md` 全文再确认                                    |

## 11. 推荐分层

| 层级         | 能力                                  | 理由                               |
| ------------ | ------------------------------------- | ---------------------------------- |
| 首启推荐     | AnySearch（匿名）、Context7（远程）   | 零本地安装、只读、Windows 无差异   |
| 能力中心可选 | ego(lite)、Playwright MCP、GitHub MCP | 价值高但需安装包 / Node / 凭据     |
| 按需         | Chrome DevTools MCP、superpowers      | 遥测或策略重叠，需用户知情         |
| 不默认提供   | Repomix                               | 与 repo-map 重叠，且有整仓外发风险 |

## 12. 待核实清单

1. ego(lite) Windows 是否仍标 beta。
2. AnySearch 匿名限额具体数值与精确工具名。
3. Context7 匿名可用性与限额。
4. OMP 对 skills.sh 安装目录、`mcp.json` header 环境变量展开的支持。
5. GitHub MCP 只读模式参数名；MCP Registry 是否 GA 及命名空间验证规则。
6. superpowers 面向 OMP 的安装命令。
