# MINDS 评测基线（Phase 2）

用同一批固定任务前后对比 Agent 能力变化，而不是凭主观感觉宣称“变聪明了”（Q5、ADR-0022 准备中）。

## 两类评测

| 工具                                    | 管什么                                    | 驱动对象                                        |
| --------------------------------------- | ----------------------------------------- | ----------------------------------------------- |
| Promptfoo（YAML 断言）                  | 策略文件/提示词回归：分类、契约渲染、拒答 | `minds-intelligence-policy` 的编译产物 + 规则   |
| Inspect AI（Dataset + Solver + Scorer） | 端到端 Agent 任务：退出码与 diff 判定     | Minds 无头模式（待建），或直接驱动 `omp` 的 RPC |

每个任务至少重复跑 3 次取中位数；同提交重复运行通过率方差目标 ≤ 5 个百分点（架构方案 §4.13，阈值待基线确定）。

## 基准任务集

`tasks/` 每份一个 JSON：`id, kind, prompt, setup（在临时目录克隆/写入的文件）, judge`。
`judge` 只有三类可机判标准：

- `exit-code`：某命令退出码（0 通过）
- `file-contains`：目标文件包含某字符串
- `diff-clean`：改动文件集合包含/不包含某路径

覆盖 7 类（Explore / Implement / Debug / Refactor / Review / Docs / Ops）各 ≥4 个，共 ≥30 个。

## 指标

通过率、证据覆盖率、谎报率、每任务 token、工具调用数、墙钟时间、越界修改率、卡死触发次数（架构方案 §4.14）。
证据相关指标由 `minds-verification` 的 GateReport 提供。

## 运行

```sh
# 提示词回归（无需模型，纯规则断言）
bunx promptfoo eval -c eval/promptfooconfig.yaml

# 端到端（需要 Minds 无头入口或 omp，Phase 2 接线中）
python eval/run_inspect.py
```

> 状态：任务集与 Promptfoo 配置已就位；Inspect 驱动需 Minds 无头模式，列为 Phase 2 后续。
