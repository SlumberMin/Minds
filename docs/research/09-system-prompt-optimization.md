# 系统提示词优化原则

## 2026-12-13 复测与当前实现

历史记录的 **约 350 token 对应当时的 PERSONALITY.md**。旧研究里的 17.5 KB、7.5 KB 对比的是模板文件体积。下面改用同一编码测量真实 RPC 请求，覆盖引擎展开后的系统消息。

在 Windows x64 通过官方 `--mode rpc-ui` 启动两个版本，使用临时工作区、相同的 67 个已发现技能、默认风格、本地模拟模型和同一条实现请求。每组都注册宿主工具、主动拒绝一次合成写入并验证未写文件，确认原文只投递一次。这里的默认组使用引擎默认模板与未增强原文，Minds 组使用生产模板、稳定追加层和逐轮指令。

| OMP    | 项目场景          | system 默认 → Minds | messages + tools 默认 → Minds |
| ------ | ----------------- | ------------------- | ----------------------------- |
| 19.6.0 | 空工作区          | 8,424 → 1,148       | 16,118 → 8,712                |
| 19.6.0 | 含 AGENTS.md 探针 | 8,547 → 1,276       | 16,247 → 8,851                |
| 19.4.6 | 空工作区          | 8,369 → 1,128       | 16,111 → 8,743                |
| 19.4.6 | 含 AGENTS.md 探针 | 8,498 → 1,256       | 16,254 → 8,882                |

19.6.0 空工作区的 system 约减少 86.4%，消息与工具合计约减少 45.9%。核心指令与默认风格合计约 190 token，其中风格本身约 34。技能目录由最初试版的 1,147 降至约 295。技能超过 8 个时只列名称，匹配后用 `skill://` 读取。其余主要为引擎追加的工具帮助、操作要求和环境。项目文件仍由引擎加载，两版均能在实际请求中读到临时项目约定。

### 复现

在仓库根目录运行。Python 脚本只有 `--tokens` 需要 `tiktoken` 与 `o200k_base` 词表，首次取词表可能联网。不加该选项统计字符数。`--omp` 可以重复指定不同版本的可执行文件。脚本对每版创建临时引擎目录和本地回环服务，只打印计数和断言结果。

```powershell
python scripts/measure-prompt.py --omp (Get-Command omp).Source --tokens
python scripts/measure-prompt.py --omp (Get-Command omp).Source --tokens --project
```

`messages + tools` 为首轮对应字段的紧凑 JSON 编码估算，不含后续交互和计费协议开销。目录、模型、时间与工具配置不同会引起变化。运行时内存预算采用更轻量的中英文估算器。两者都无法推断供应商账单、缓存命中率或任务成功率。评估任务质量还需在相同模型、工具和成本条件下做多轮独立比较。

当前设计见 [ADR-0031](../process/adr/0031-session-prompt-and-evidence.md)。下面保留旧版探索过程，旧的全局文件组合与脚本不再是 Minds 的设置入口。

## 历史方案

> OMP `SYSTEM_TEMPLATE.md` 定制：默认 ~17.5 KB → ~7.5 KB（-57%）。

## 研究来源

| 来源                              | 关键发现                                              |
| --------------------------------- | ----------------------------------------------------- |
| **Claude Code v2.1.34**           | 身份两句话；反谄媚独立段；人格散布在 tone/tasks/care  |
| **Anthropic Context Engineering** | context rot；最小高信号 token；examples > rules       |
| **SePO (2026.06)**                | 提示词可被自动优化超越手工；self-improvement 贡献最大 |
| **Sourcegraph (2026.09)**         | 指令矛盾 > 长度；学科本质是减法                       |
| **OvalEdge (2026.10)**            | write/select/compress/isolate 四操作；prefix caching  |
| **Awesome-Self-Improving-Agents** | 4 范式：标量→定性→种群→文本梯度                       |

## 八条原则

1. **最小高信号 token** — 每个 token 证明自己的价值
2. **Right altitude** — 太具体→脆弱，太笼统→无信号
3. **示例 > 规则** — 一个典型示例 > 十条抽象规则
4. **前置高优先级** — 核心原则放最前 → cache 友好
5. **去重与减法** — 同一概念只出现一次
6. **指令一致性** — 新规则不冲突；标签必须平衡
7. **条件渲染** — 没有的工具不占 token
8. **稳定前缀** — 行 1–23 不变 → cache hit → 0.1x

## 修改检查清单

- [ ] `{% if %}` == `{% endif %}`
- [ ] 不与行 1–10 重复
- [ ] 未改变静态前缀

## 定制文件结构（六层组合）

OMP 模板只有 `{{ personality }}` 一个注入点。用 `omp-style.sh` 组合六层为单层：

```
IDENTITY.md          ← Claude Code 核心哲学（5 行，基础层）
styles/<name>.md     ← 沟通风格（极简 + 示例）
PREFERENCES.md       ← 偏好（输出/错误/压缩/工具/emoji/解释/建议/注释）
REVIEW_LEVEL.md      ← 审查严格度
ANTI_SYCOPHANCY.md   ← 反谄媚（优化层）
LANGUAGE.md          ← 语言（优化层）
        ↓ omp-style.sh compose
    PERSONALITY.md   ← OMP 加载此文件（31 行 / ~350 tokens）
```

| 文件                  | 作用                                                   | 可独立编辑 |
| --------------------- | ------------------------------------------------------ | ---------- |
| `SYSTEM_TEMPLATE.md`  | 替换整个系统模板（Jinja）                              | ✓          |
| `IDENTITY.md`         | Claude Code 核心哲学（5 行压缩版）                     | ✓          |
| `PREFERENCES.md`      | 个人偏好开关（8 项）                                   | ✓          |
| `REVIEW_LEVEL.md`     | 代码审查严格度                                         | ✓          |
| `ANTI_SYCOPHANCY.md`  | 禁止谄媚规则                                           | ✓          |
| `LANGUAGE.md`         | 语言偏好                                               | ✓          |
| `styles/*.md`         | 风格预设（concise/friendly/minimal/thorough/reviewer） | ✓          |
| `PERSONALITY.md`      | 组合产物（勿手动编辑）                                 | ✗          |
| `TITLE_SYSTEM.md`     | 会话命名规则                                           | ✓          |
| `APPEND_SYSTEM.md`    | 追加到系统提示词末尾                                   | ✓          |
| `styles/omp-style.sh` | 管理脚本（status / compose / switch）                  | ✓          |

## omp-style.sh 命令

```bash
omp-style status     # 显示当前配置全貌
omp-style compose    # 重新组合 PERSONALITY.md（保持当前风格）
omp-style <style>    # 切换风格并组合
```

## Claude Code 人格设计要点

1. **极简身份** — "You are Claude Code, Anthropic's official CLI for Claude." 两句话，零人设
2. **反谄媚独立段** — 明确禁止 "Great question!" / "You're absolutely right"
3. **人格分散** — 不在一个块里，散布在 tone / tasks / care 各段
4. **v2.1.34 删了 "Professional objectivity"** — 说明反谄媚可以内嵌到身份层而非独立大段
5. **行动导向** — 大量 "doing tasks" 指令，不空谈
6. **Good/Bad 示例** — 每个风格预设都配正反例，examples > rules

## 分层逻辑

默认 = Claude Code 极端简洁（IDENTITY + concise），不做任何优化。
优化版 = 在基础上叠加反谄媚 + 偏好 + 语言规则。
其他风格 = 保持 Claude Code 身份，换沟通方式。
