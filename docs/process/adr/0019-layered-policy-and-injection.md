# ADR-0019 五层提示词与 OMP 注入通道

> 2026-12-13 更新。会话模板、注入时机与证据展示以 [ADR-0031](0031-session-prompt-and-evidence.md) 为准。

状态：已接受（2026-12-11）

## 背景

智能能力层不把规则塞进一段超长 system prompt，而是分层、可组合、按任务动态加载（架构方案 §5）。

## 决策

- 新增 crate `minds-intelligence-policy`，承载 L4：按规则识别任务类型（Q9-A，不调用 LLM 分类）、每种任务一份策略文件、任务契约（目标、完成条件、约束、预算）。
- L1–L3 稳定前缀经 vendored `LaunchOptions.append_system_prompt` 对应字段注入（`--append-system-prompt`）。字段已存在且不在宿主拒绝名单内；runtime-omp 新增 `OmpLaunch.append_system_prompt` 并拼接启动参数。会话中途是否可变仍待核实，当前按“每会话一次”处理。
- L4 Task Contract 由宿主在用户提交 Prompt 时以结构化块 prepend 到首条消息（Q1-A）；同一契约另行记录在 SessionPolicy 中，`policy.get` 工具可按需拉取（Q1-B 预留）。
- 策略文件放 Minds 自有数据目录 `policies/`，不写 `~/.omp`（AGENTS.md 规则 4）。

## 后果

- 契约进入对话历史，可能被上下文压缩带走——这是 Q1-A 的已知代价，后续用 HostTool 拉取（L5）补强。
- 内置默认策略随 crate 内嵌，用户目录可覆盖。

## 备选

直接走 HostTool 按需拉取（Q1-B 单选）：不污染历史，但依赖模型主动调用，确定性不足，故只作补充。
