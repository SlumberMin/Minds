# 系统提示词优化原则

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
