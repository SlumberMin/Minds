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

| 文档                                                             | 内容                                                                        |
| ---------------------------------------------------------------- | --------------------------------------------------------------------------- |
| [claude-code.md](claude-code.md)                                 | Claude Code：Skills 渐进披露、Subagent、Hooks、checkpoint、output-style     |
| [codex.md](codex.md)                                             | Codex CLI：app-server 协议、apply_patch、TurnContext、sandbox/approval      |
| [zcode.md](zcode.md)                                             | ZCode：插件 manifest、node_repl 共享宿主、design 插件的质量守门             |
| [hermes.md](hermes.md)                                           | Hermes：SQLite+FTS5 会话检索、SOUL/USER/MEMORY 分层人设、懒加载工具         |
| [workbuddy.md](workbuddy.md)                                     | WorkBuddy：逐路径沙箱规则表、五段式人设文件、插件 marketplace、file-history |
| [qwen-kimi-dsh.md](qwen-kimi-dsh.md)                             | Qwen Code、Kimi Code、DeepSeek Harness 的机制与架构                         |
| [dsh-workflow-boost.md](dsh-workflow-boost.md)                   | 用户自研 DSH 插件的 15 个模块与背后吸收的机制（含优先级）                   |
| [**../07-mechanisms-to-adopt.md**](../07-mechanisms-to-adopt.md) | **汇总：可吸收机制总表 + Minds 落点 + 优先级**                              |

## 一句话结论

各家赢的不是"模型能力"，而是**上下文纪律**与**工作方式**。对 Minds 而言，最值得吸收的集中在六个方向：

1. **上下文分层**：稳定前缀 + 尾部注入 + 按需加载（Skills 渐进披露是最成熟的范式）。
2. **可回退**：文件级 checkpoint / undo / rewind 是长任务的刚需，不是锦上添花。
3. **可观测的成本**：缓存命中率归因（expected vs unexpected rebuild）是生产 Agent 的第一指标。
4. **权限是显式状态**：逐路径 read/write/delete 三态规则表，比单一"yolo / ask"模式更可控。
5. **插件边界清晰**：声明式 manifest + 能力共享宿主（如 ZCode 的 `node_repl`）+ 单一入口 skill。
6. **人设与记忆分层**：SOUL / IDENTITY / USER / MEMORY 分文件，跨工具可迁移。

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
