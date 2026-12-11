# ADR-0024 记忆存储：Markdown 真相源 + SQLite FTS5

状态：已接受（2026-12-11）

## 背景

架构方案 Q6-A：记忆需要用户可读可改，同时要能快速检索；验收 §4.13 要求按项目隔离（OWASP LLM08）、注入预算严格不超。

## 决策

- 新增 crate `minds-memory`：每条记忆是 `<app_data>/memory/<scope>/<id>.md`（front matter 含 id、invalid），为唯一真相源；同目录 `.index.sqlite` 的 FTS5 表由 Markdown 派生，可随时重建，检索按 BM25 排序。
- Scope：`Global` 或 `Project(workspace_id)`，目录名经字符白名单清洗防路径穿越；检索永不跨 scope。
- 写操作借鉴 Mem0：Add / Update / Invalidate / Noop。失效记忆保留在磁盘可审计，但不进入索引。
- 查询文本拆成带引号的词并以 OR 连接，用户输入不会被解释成 FTS 语法。
- 新增 crate `minds-context-compiler`：按优先级拼装 L5 层（repo-map、记忆命中等），整项保留或丢弃、不截断；输出分层 token 账，已用量永不超过预算；每层包 `<minds-context source=… trust="data">` 来源标签（OWASP LLM01）。
- Tauri 命令：`list_memories`、`search_memories`、`upsert_memory`，scope 由宿主根据 workspace id 推导。写入来自 UI 显式操作，或经 ADR-0029 审批卡确认的“记住：”候选。

## 后果

- 索引按文件增量同步：`files` 表记录每个 Markdown 的 (mtime, size)，检索前只重新解析变化的文件，删除的文件同步删行；外部直接编辑 Markdown 也会被识别。删除 `.index.sqlite` 即可完整重建。
- token 估算为 chars/4 近似，偏保守。
- context-compiler 已接入 `submit_command`：Prompt 先按会话 cwd 定位工作区，检索项目记忆（上限为预算的 3/4）与全局记忆，在 800 token 预算内编译后前置到提示词，然后才进入策略合约注入。任何失败都会原样放行提示词。
- repo-map 作为第一层注入（上限为预算的 1/2）：首次请求在后台线程构建、本回合不注入，后续回合读缓存，不阻塞 OMP 回合（S5）。每个工作区根目录挂一个 notify 监听器，源文件变更即丢弃缓存（忽略 target、.git、node_modules、dist、.turbo），下一回合后台重建；构建期间发生的变更会标记为脏，构建结果直接丢弃。监听器启动失败时退回到重启才重建。
- 自动记忆提取见 ADR-0029：规则版，用户提交时识别，Confirm 卡批准后才落盘。

## 备选

SQLite 为真相源 + 导出 Markdown：一致性更强，但用户不能直接编辑文件，不采用。
