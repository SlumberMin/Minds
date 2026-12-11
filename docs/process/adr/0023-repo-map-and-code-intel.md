# ADR-0023 Repo Map 与代码智能

状态：已接受（2026-12-11）

## 背景

Agent 在陌生代码库中靠逐个读文件建立结构认知，费 token 且易遗漏。架构方案 §4.11 要求统一的符号索引接口：结构层内嵌，语义层（LSP）外部进程。

## 决策

- 新增 crate `minds-repo-map`：tree-sitter 解析 Rust / TypeScript / JavaScript / Python，借用 Aider 的 `*-tags.scm` 查询（Apache-2.0，已登记 THIRD-PARTY-NOTICES）提取定义与调用引用，按引用图做个性化 PageRank（focus 文件为种子），在 token 预算内渲染。
- 新增 crate `minds-code-intel`：`SymbolIndex` trait（outline / definition / references / precision）。当前仅 `StructuralIndex`（Precision::Structural）；语义层以 rust-analyzer / TS language service 外部进程实现同一 trait，调用方语义优先、结构兜底。
- 暴露方式：HostTool `repo_map`（只读，focus + token_budget，预算夹在 100–8000）与 Tauri 命令 `get_repo_map`。Q7-A：暂不提供 MCP 外壳。
- 遍历有界：最多 2000 个文件，跳过 `.git`、`node_modules`、`target`、`dist`、`build`、`vendor`、`coverage` 及点目录。
- 每种语言的查询只编译一次（`OnceLock` 缓存）。

## 依据

在本仓库实测（416 个文件 / 4747 个符号）：查询缓存前 debug 构建 35.4s；缓存并跳过 vendor 后 debug 2.3s、release 0.8s；1000 token 预算实际渲染约 890 token。

## 后果

- 结构层的引用只到文件粒度（line=0），重名符号无法区分，需语义层补足。
- 每次调用全量重建；增量索引与文件监听缓存留待后续。

## 备选

- ast-grep 作为提取引擎：规则更易写，但 tags 查询已有成熟语料，先不引入。
- 直接上 LSP：精度高，但启动慢、依赖工具链，不适合作为默认兜底。
