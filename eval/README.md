# MINDS 评测基线

用同一批固定任务前后对比 Agent 能力变化，而不是凭主观感觉宣称「变聪明了」。

## 两类评测

| 工具                       | 管什么                                           | 驱动对象                                     |
| -------------------------- | ------------------------------------------------ | -------------------------------------------- |
| Promptfoo（YAML 断言）     | 策略层回归：任务分类、契约渲染（纯规则，无模型） | `minds-intelligence-policy` 的规则与编译产物 |
| eval-runner（Rust 二进制） | 端到端任务：通过率、耗时分位、A/B 对比           | 真实 OMP（`--live`）或仅种子结构判定（离线） |

## 基准任务集

`tasks/` 每份一个 JSON：`id, kind, prompt, files`（种子文件）, `judge`。

`judge` 四类可机判标准：

- `exit-code`：某命令退出码（0 通过），按平台选 shell；
- `file-contains`：目标文件包含某字符串；
- `diff-includes`：目标文件相对种子快照被修改或新建；
- `diff-excludes`：目标文件相对种子快照未被修改。

覆盖 7 类任务（Explore / Implement / Debug / Refactor / Review / Docs / Ops），共 30 个。

## 指标与对比

运行结束输出总览与分种类摘要（通过率、均值/中位/p95 耗时）。两次运行的结果文件可用 `--compare` 做 A/B 对比：两臂通过率的 Wilson 95% 区间、差值、两比例 z 检验与裁决——样本小于 30/臂时结论标注「仅供参考」（评测规模小，点估计会骗人）。

## 运行

```sh
# 提示词回归（无需模型，纯规则断言）
bunx promptfoo eval -c eval/promptfooconfig.yaml

# 离线自检（只判定种子文件不被改动时的结构，验证判定逻辑，不是模型运行）
cargo run -p minds-eval-runner -- --limit 2

# 端到端实运行（需要 omp 与可用模型额度，临时目录隔离、yolo 审批）
cargo run -p minds-eval-runner -- --live --tasks implement-sum

# 每任务重复多遍（结果末尾按任务打印通过计数）
cargo run -p minds-eval-runner -- --live --repeat 3 --tasks implement-sum

# 对比两次结果
cargo run -p minds-eval-runner -- --compare baseline.json candidate.json
```

实运行二进制：`$MINDS_OMP_BIN` 或 PATH 中的 `omp`。诊断：`MINDS_EVAL_DEBUG=1` 打印回合结果，`MINDS_EVAL_KEEP=1` 保留任务临时目录。

## 状态

- 已落地：任务集、判定逻辑、四类判定标准、指标统计、A/B 对比、实运行链路（冒烟已通到模型层）。
- 未做：同一任务多遍取中位数与方差门槛（架构方案 §4.13 待基线确定后启用）。
