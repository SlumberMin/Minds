# 基于 Nanolize 的代码瘦身计划

**状态：** 执行中 · 基线已建立  
**日期：** 2026-12-12  
**工具：** NVIDIA Nanolize（https://github.com/NVlabs/nanolize）

## 一、Nanolize 是什么（已核实，非推测）

- 从零重写的 Agent 工作流工具：安装（`uv tool install` 或 pipx/venv，需 Python 3.11+、Git 与
  已登录的编码 Agent），再通过 Claude Code / Codex / Gemini 的插件命令
  （`/nanolize:nanolize path/to/repo` 等）或 MCP（`nanolize serve`）驱动已安装的编码 Agent
  在隔离运行区 `nanolize-runs/<repo>/` 内做能力盘点、冻结行为检查、独立重写与验证；
  桌面会弹本地页面选择保留能力。官方示例仓普遍减 30–95% tokens（同口径统计）。
- Claude Code 与 Gemini 运行器还要求 `bwrap`（bubblewrap）沙箱。

## 二、本机与本仓的可行性结论

| 项                                | 现状                                                       | 结论                                                                                                   |
| --------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| Python 3.12 / uv / claude / codex | 齐全                                                       | 工具本体可装                                                                                           |
| bwrap                             | Windows 无此二进制                                         | Claude/Gemini 运行器不可用；本会话也不是三者任一，无法按其隔离工作流驱动                               |
| 驱动方式                          | 无人值守开关（`scope=all unattended=on`）存在              | 需插件+MCP 面板交互，不适合在本会话内伪造执行                                                          |
| 仓库红线                          | `crates/vendor/omp-rpc` 逐字节上游保真（运行时锁哈希门禁） | 整仓从零重写会摧毁 vendor 边界与锁协议，**禁止整仓 nanolize**                                          |
| 分支要求                          | 任务书要求独立分支不直推主干                               | 与本仓「每批全门禁绿后主干推进」约定冲突；采用独立分支承载高风险重写、低风险去重直接主干的折中（见下） |

因此不执行「整仓一键重写」，而是采用 Nanolize 的工作方法（能力盘点→行为冻结→
模块级独立重写→行为验证）在**自有模块**上逐个落地；Nanolize 本体安装与能力盘点
作为独立一步在隔离目录尝试，其产物只作参考、不直接合并。

## 三、行为基线（瘦身前冻结）

- `bun run check:all` 全绿（前端 ~430 例、Rust ~670 例、六道门禁）。
- 关键行为由现有测试覆盖：契约校验/规范化、状态机、网关校验与重试、配方、
  追踪存储与脱敏、审批复核、上下文预算、恢复决策、评测指标与对比。
- 已知不可自动验证项（不假装通过）：真实模型回合（当前账号额度 429）、
  桌面真机（安装包/玻璃/审批弹窗）、macOS/Linux 本机不存在。

## 四、瘦身优先级与候选（自有代码）

| 级   | 候选                                                                 | 处置                                                      |
| ---- | -------------------------------------------------------------------- | --------------------------------------------------------- |
| P0   | 重复的 JSON 形状校验、重复的时间格式化、重复的路径规范化             | 已在审计各批消解大半；本轮扫尾核对                        |
| P1   | 配置读写事务、错误分类、日志                                         | 已统一（settings update、ErrorCategory、logging）         |
| P2   | 无调用方模块（feature 门控的 health/pipeline/testing/trace/version） | 核查后删除或保留并标注（默认关闭是既定决策，见 ADR-0017） |
| P3   | 独立小 crate（recovery、schema-validator、context-compiler 三模块）  | 行为冻结后可独立重写对比，行数收益有限则保留              |
| 禁区 | `crates/vendor/`、runtime-omp 协议翻译核心、审批复核内核、契约校验器 | 只修缺陷，不做形态重写                                    |

## 五、执行记录

见工作日志与各批提交。本计划随执行推进更新量化对比（统一口径：git ls-files 一方代码行数）。

## 六、执行记录（首轮）

- 盘点工具：`nanolize inspect`（446 文件 / 83442 行；仅报 2 个复杂度候选，均在一次性探针脚本）与 `count-tokens` 分目录基线：crates 307255、packages 56186、apps/desktop/src 294618、eval 14648、scripts 24996（总计约 69.8 万 tokens，同口径）。注：连根统计被其自身上限拒绝（>10000 文件/128MiB），且错误处理在 Windows 上还有 SIGKILL 崩溃——工具自身问题，已记录。
- 工具本体已装（uv tool install，nanolize 1.0），但其重写工作流需要 Claude/Codex/Gemini 插件驱动与 bwrap 沙箱，本会话不可达；采用其工作方法（盘点→冻结→模块级重写→验证）在自有代码上落地。
- 首轮去重：桥层样板收敛到 `bridge/parse.ts`（asRecord/asStringField/asStringArrayField/asNumberField），迁移 agents、skills、sessions 三文件；错误文案保持不变，桥层测试全过。
- 分支：`refactor/nanolize-slim`（基线 97e4856 + 计划文档 ae90b37），本轮提交待分支整体验证后由用户决定合并。

## 七、量化进展（同口径 count-tokens）

| 目录               | 基线  | 当前  | 变化                                                      |
| ------------------ | ----- | ----- | --------------------------------------------------------- |
| crates/tool-system | 53308 | 53246 | −62（引用解析双实现合一，另 Pipeline 错误结果不再记成功） |

其余目录基线见第三节。注：桥层 token 并入 apps/desktop/src 目录统计。

- 第二轮：recipe/pipeline 引用解析合一 + Pipeline is_success 判定。
- 第三轮：点段消解双实现合一（runtime::resolve_dot_segments 单一来源，tool-system 复用）。

| 目录轮次                                                | token 变化 |
| ------------------------------------------------------- | ---------- |
| crates/tool-system 基线 53308 → 二轮 53246 → 三轮 52977 | 累计 −331  |
- 第四轮：有界等待三实现（git run_bounded / omp cli_output / capability output_with_timeout）收敛到 `minds-runtime::console::{wait_bounded,output_bounded}` 单一实现；capability 一处保留超时入参差异走同一原语。

| crates/git 基线（未单测） | 当前 10155（含共享原语迁入 runtime，净量以 runtime 目录计） |
| ------------------------- | ----------------------------------------------------------- |
- 第五轮：删除无任何调用方的 `file-viewer.tsx`（92 行，Monaco 已完全取代其只读查看职责）。

## 八、分支量化（同口径 count-tokens，基线 97e4856）

| 目录             | 基线   | 当前   | 变化            |
| ---------------- | ------ | ------ | --------------- |
| crates           | 307255 | 306807 | −448            |
| packages         | 56186  | 56186  | 0               |
| apps/desktop/src | 294618 | 293935 | −683            |
| eval             | 14648  | 14648  | 0               |
| scripts          | 24996  | 24996  | 0               |
| 合计             | 697703 | 696572 | −1131（−0.16%） |

分支 diff 总览：15 文件，+336 / −401（净 −65 行；含本计划与日志文档）。
token 净减主要来自删无用组件与三处双实现合一；行数口径与 token 口径不同，故并列。
构建耗时/启动耗时：未测（不编造）；测试通过率：基线与每轮后均全绿（见各轮记录）。

## 九、未解决与人工审核建议

- Nanolize 原生重写流（插件驱动 + bwrap + 能力面板选择）本机不可达；如需启用：
  在装有 bubblewrap 的 Linux/WSL2 环境用 Codex 插件跑单模块 scope（建议从
  `crates/context-compiler` 或 `packages/expression` 这类纯逻辑模块开始），产物走独立分支人工审。
- `count-tokens` 连根统计被其自身上限拒绝，且其错误路径在 Windows 有 SIGKILL 崩溃
  （工具自身缺陷），本计划的逐目录口径即其官方替代用法。
- 高风险区（vendor 逐字节保真、runtime-omp 协议翻译、审批复核内核）本轮只做缺陷修复，
  不做形态重写；如需继续瘦身，优先处理 hooks/skills 等桥层长尾文件的同类样板，
  但需逐个核对错误文案一致性后迁移。
- 第六轮：capability 本地输出等待改为共享原语薄封装；bridge/mcp 与 bridge/settings 样板迁移到 parse.ts。

| crates | 307255 → 306578 | −677 |
| apps/desktop/src | 294618 → 293733 | −885 |

- 第六轮：capability 等待委托共享原语；bridge/mcp 与 bridge/settings 样板迁移。
- 第七轮：bridge/checks 与 bridge/memory 样板迁移（保留各自错误文案）。
- 第八轮：thinking 解析双实现合一到 validate-primitives。

## 十、最终量化（基线 97e4856，count-tokens 同口径）

| 目录             | 基线   | 当前   | 变化            |
| ---------------- | ------ | ------ | --------------- |
| crates           | 307255 | 306578 | −677            |
| packages         | 56186  | 56129  | −57             |
| apps/desktop/src | 294618 | 293561 | −1057           |
| eval             | 14648  | 14648  | 0               |
| scripts          | 24996  | 24996  | 0               |
| 合计             | 697703 | 695912 | −1791（−0.26%） |

分支 diff（97e4856..HEAD）：23 文件 +429/−558（净 −129 行，含文档）。
去重天花板说明：本仓在审计期已消解主要重复，本轮收益集中在桥层样板与
四处双实现合一；剩余重复多为镜像类型声明（Rust↔TS 契约必需）与设置区
同构小节（语义相近但字段不同），强行合并收益小于风险。
