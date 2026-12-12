# 思考等级（Thinking Level）设计

**状态：** 已实施
**日期：** 2026-12-12
**参考：** ccswitch（farion1231/cc-switch）、magpie（yetone/magpie）

---

## 一、背景

ccswitch 和 magpie 都实现了 reasoning effort 控制：

| 项目     | 档位                                                             | 实现方式                                                       |
| -------- | ---------------------------------------------------------------- | -------------------------------------------------------------- |
| ccswitch | 8 档：minimal / low / medium / high / xhigh / max / ultra / none | 生成模型目录 JSON，per-model 配置 `supported_reasoning_levels` |
| magpie   | 5 档：low / medium / high / xhigh / max + Ultrathink / Ultracode | 滑块 UI + 网关层翻译 effort 到各 API 格式                      |

两者都是**自己造档位**：ccswitch 写模型目录、magpie 在网关层改写请求。调研 OMP 的 RPC 接口后确认，Minds 不需要任何一层——OMP 原生就有思考等级。

## 二、关键发现：OMP 原生支持

`omp_rpc` 里已有完整的等级机制：

| wire 类型                                                                       | 含义                                                                          |
| ------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| `ThinkingLevel`                                                                 | 实际生效的等级（Inherit / Off / Minimal / Low / Medium / High / Xhigh / Max） |
| `ConfiguredThinkingLevel`                                                       | 用户配置的等级，比上面多一个 `Auto`                                           |
| `SetThinkingLevelCommand`                                                       | 切换当前会话等级的 RPC 命令                                                   |
| `SessionState.thinking_level` / `configured_thinking_level` / `thinking_levels` | 当前等级、已配置等级、**该模型接受的全部等级**                                |

所以设计从「写 `models.yml`」改成「透传 RPC」：

- 不写任何 OMP 配置文件——等级是**会话级**的，运行时自己持久化；
- 档位不由 Minds 定义，而是**运行时报什么就显示什么**（`thinking_levels`），模型不支持思考时列表为空，选择器整个不出现；
- 运行时会把不支持的等级钳制到模型接受的范围内，所以选择后以 `model-changed` 回传的状态为准，UI 不做乐观更新。

## 三、Minds 侧的映射

领域层 `minds_runtime::domain::ThinkingLevel` 用 kebab-case 八个值，与 wire 一一对应：

`auto` · `off` · `minimal` · `low` · `medium` · `high` · `xhigh` · `max`

`auto` / `off` 是模式（让运行时选 / 关闭思考），其余是按代价递增的 effort。

## 四、数据流

```
用户在模型选择器里点一个等级
  → bridge/setThinkingLevel(sessionId, level)
    → Tauri command set_thinking_level
      → SessionManager.submit(HostCommand::SetThinkingLevel)
        → runtime-omp → omp_rpc::SetThinkingLevelCommand
          → 运行时钳制并应用
            → model-changed 事件带回 thinkingLevel / thinkingLevels
              → 会话 store 更新 → 选择器与徽章刷新
```

## 五、文件归属

| 文件                                                                      | 改动                                                                                    |
| ------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| `crates/runtime/src/domain.rs`                                            | 新增 `ThinkingLevel` 枚举、`HostCommand::SetThinkingLevel`、`ModelChanged` 的两个新字段 |
| `crates/runtime-omp/src/lib.rs`                                           | wire ↔ 领域映射、`announce_model` 填充等级、命令处理                                    |
| `apps/desktop/src-tauri/src/session.rs`                                   | `SessionModel` 快照带上等级                                                             |
| `apps/desktop/src-tauri/src/commands/settings.rs`                         | 新增 `set_thinking_level` 命令                                                          |
| `packages/runtime-contract/src/domain.ts`                                 | `ThinkingLevel`、`THINKING_LEVELS`、`SessionModel` 与 `model-changed` 字段              |
| `packages/runtime-contract/src/validate-event.ts` / `validate-session.ts` | 边界校验等级字段                                                                        |
| `apps/desktop/src/bridge/settings.ts`                                     | `setThinkingLevel()`                                                                    |
| `apps/desktop/src/components/model-picker.tsx`                            | 选择器面板里的「思考深度」一栏                                                          |
| `apps/desktop/src/components/model-picker-model.ts`                       | 等级的中文标签                                                                          |

## 六、不做的事

- 不写 `models.yml`：等级由运行时持有，Minds 不碰用户配置（AGENTS.md 规则 4）。
- 不做 Ultrathink / Ultracode（magpie 特有，需 prompt 前缀 hack）。
- 不做 per-task 自动调节（Phase 2 的 Context Compiler 再考虑）。
- 不做等级可视化图表（无数据支撑时不展示）。

## 七、验收标准

1. 用户可在模型选择器面板里切换思考深度——已实现。
2. 只显示该模型接受的等级；模型不支持思考时不显示这一栏——由 `thinking_levels` 驱动。
3. 切换后以运行时回传的 `model-changed` 为准，不做乐观更新。
4. OMP 实际请求携带正确的 effort 参数——由 `SetThinkingLevelCommand` 保证。
