# Harness 机制调研总览

> 目的：系统盘点主流 Agent / Harness 在产品化过程中真正"赢在机制"的设计，作为 Minds 后续实现与插件体系的吸收清单。
>
> 调研对象分三组：
>
> | 组             | 对象                                                                                                | 证据来源                                                                 |
> | -------------- | --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
> | **本机可实测** | Claude Code 2.1.334、Codex CLI 0.174.0、ZCode（含 18 个插件包）、Hermes、WorkBuddy                  | 直接读取安装目录、`~/.<tool>/` 状态目录、`--help` 输出                   |
> | **公开仓库**   | Qwen Code、Kimi CLI、DeepSeek Harness（DSH）                                                        | 官方仓库 README / 文档                                                   |
> | **既有底稿**   | Cline、OpenCode、Aider、OpenHands、SWE-agent、Goose、Crush、Gemini CLI、Kilo、Manus、Anthropic 研究 | 见 `dsh-workflow-boost` 的 `_research/` 底稿（用户先前调研，已整理入库） |

## 文档索引

| 文档                                                                 | 内容                                                                                                                                         |
| -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| [claude-code.md](claude-code.md)                                     | Claude Code：`file-history` 路径哈希寻址、`compact_boundary`、33 个 hook 事件与逐事件 exit 语义、Skill frontmatter 预算、20/3 并发与嵌套上限 |
| [codex.md](codex.md)                                                 | Codex CLI：app-server 实测握手、`--experimental` 前后两套协议规模、Thread 分页历史、TurnContext、沙箱实测、审批决策枚举                      |
| [zcode.md](zcode.md)                                                 | ZCode：插件 manifest 全字段、`ui.surfaces` 规范落后于实现、Skill 五键白名单与 1024 截断、两种 `js` 生命周期、四层设计守门                    |
| [hermes.md](hermes.md)                                               | Hermes：SQLite+FTS5 会话检索、SOUL/USER/MEMORY 分层人设、懒加载工具                                                                          |
| [workbuddy.md](workbuddy.md)                                         | WorkBuddy：逐路径沙箱规则表、五段式人设文件、插件 marketplace、file-history                                                                  |
| [qwen-kimi-dsh.md](qwen-kimi-dsh.md)                                 | Qwen Code、Kimi Code、DeepSeek Harness 的机制与架构                                                                                          |
| [dsh-workflow-boost.md](dsh-workflow-boost.md)                       | 用户自研 DSH 插件的 15 个模块与背后吸收的机制（含优先级）                                                                                    |
| [dsh-pilot.md](dsh-pilot.md)                                         | 桌面操作插件：DPI 一致、交付尺寸契约、常驻 worker、风险分级、UIA 控件树、semver 双评估器陷阱                                                 |
| [context-engineering-toolbox.md](context-engineering-toolbox.md)     | Aider Repo Map 排名算法、LLMLingua 两代、codebase-memory-mcp 图谱、context7 文档时效                                                         |
| [agent-ui-protocols.md](agent-ui-protocols.md)                       | AG-UI 31 事件 / A2UI 白名单组件 / CopilotKit 三档生成式 UI / assistant-ui 协议适配                                                           |
| [code-intel-and-tooling.md](code-intel-and-tooling.md)               | Serena 的 LSP 符号编辑、Composio 会话化工具、ast-grep / tree-sitter / esbuild                                                                |
| [ecosystem-and-multi-runtime.md](ecosystem-and-multi-runtime.md)     | Ouroboros 规格优先、ego-lite 并行浏览器、Mastra 暂停恢复、DS-Bot、Taskboard 三消费方、已停维护项目                                           |
| [memory-and-protocols.md](memory-and-protocols.md)                   | OpenViking 文件系统记忆、claude-mem 三级检索、TencentDB L0–L3、A2A / MCP Apps / Agent Skills 标准                                            |
| [durable-execution.md](durable-execution.md)                         | Temporal 确定性重放 vs DBOS 检查点 vs LangGraph 图式编排                                                                                     |
| [sandbox-and-observability.md](sandbox-and-observability.md)         | E2B 隔离沙箱、Daytona（已停维护）、Langfuse / Phoenix / OpenLLMetry 的 OTel 路线                                                             |
| [small-tools-search-and-export.md](small-tools-search-and-export.md) | 一个核心多种形态、keyless 搜索、浏览器复用登录态、会话导出                                                                                   |
| [platform-sdks.md](platform-sdks.md)                                 | DeerFlow / OpenAI Agents / Google ADK / MAF / AWS AgentCore / Cloudflare；BrowserSkill、MobileAgent、FlowGram、托管 Agent                    |
| [control-planes.md](control-planes.md)                               | T3 Code（控制平面 / ACP 接入 / 四档权限）、ORCA（Bot 舰队 / Chat⇄Terminal）、PASEO（自组织编排）                                             |
| [**../07-mechanisms-to-adopt.md**](../07-mechanisms-to-adopt.md)     | **汇总：可吸收机制总表 + Minds 落点 + 优先级**                                                                                               |

## 一句话结论

各家赢的不是"模型能力"，而是**上下文纪律**与**工作方式**。对 Minds 而言，最值得吸收的集中在六个方向：

1. **上下文分层**：稳定前缀 + 尾部注入 + 按需加载（Skills 渐进披露是最成熟的范式）。
2. **可回退**：文件级 checkpoint / undo / rewind 是长任务的刚需，不是锦上添花。
3. **可观测的成本**：缓存命中率归因（expected vs unexpected rebuild）是生产 Agent 的第一指标。
4. **权限是显式状态**：逐路径 read/write/delete 三态规则表，比单一"yolo / ask"模式更可控。
5. **插件边界清晰**：声明式 manifest + 能力共享宿主（如 ZCode 的 `node_repl`）+ 单一入口 skill。
6. **人设与记忆分层**：SOUL / IDENTITY / USER / MEMORY 分文件，跨工具可迁移。
7. **边界结构化**：审批带路径清单、命令声明所需工具、插件校验越界 —— 让"允许什么"成为可枚举的数据，而不是散文。

## 方法说明

三份本机报告（Claude Code / Codex / ZCode）经过两轮：第一轮由主会话粗读，第二轮由独立分析逐个核实并**纠正了第一轮的数字**。典型例子：

- Codex 的协议规模取决于是否带 `--experimental`：带为 43 / 442 / 981，不带为 37 / 293 / 806。两套数字都成立，但前提必须写明。
- Claude 的 `file-history` 文件名是 `sha256(绝对路径)[..16] + "@vN"`，经三组真实样本验证；初稿引用的 bundle 偏移有 6 处来自抽取文本而非二进制，已逐条回查修正。
- ZCode 的 `ui.surfaces` 字段在实现里有强校验，但官方插件规范完全没写 —— 这是"规范落后于实现"的实例，不能当成契约使用。

## 证据分级约定

全文统一使用：

| 标记         | 含义                                                     |
| ------------ | -------------------------------------------------------- |
| **【本机】** | 直接读取本机安装目录或状态目录，可复核                   |
| **【公开】** | 官方仓库 / 官方文档，带 URL                              |
| **【底稿】** | 来自 `dsh-workflow-boost` 的先期调研，已标注原始证据强度 |
| **【推断】** | 基于上述证据的行为推断，未做运行时验证                   |
| **未核实**   | 找不到证据                                               |

> 注意：`dsh-workflow-boost/_research` 中的部分条目来自 web 抓取（DeepSeek 402 时期改用 web_fetch），其"强弱"判定沿用底稿原意；本文不把推断写成事实。
