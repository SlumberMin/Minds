# 思考等级（Reasoning Effort）设计

**状态：** 设计方案 · 待实施  
**日期：** 2026-12-12  
**参考：** ccswitch（farion1231/cc-switch）、magpie（yetone/magpie）

---

## 一、背景

ccswitch 和 magpie 都实现了 reasoning effort 控制：

| 项目 | 档位 | 实现方式 |
|------|------|----------|
| ccswitch | 8 档：minimal / low / medium / high / xhigh / max / ultra / none | 生成模型目录 JSON，per-model 配置 `supported_reasoning_levels` |
| magpie | 5 档：low / medium / high / xhigh / max + Ultrathink / Ultracode | 滑块 UI + 网关层翻译 effort 到各 API 格式 |

OMP 底层已支持 reasoning effort 参数透传。Minds 只需在 UI 层提供选择，写入模型配置即可。

## 二、设计决策

### 2.1 档位选择

采用 **5 档**，不用 ccswitch 的 8 档（过多且 ultra/max 语义重叠）：

| 档位 | 语义 | 对应 API 值 | 适用场景 |
|------|------|-------------|----------|
| `low` | 快速回答 | `low` | 简单问答、格式化、翻译 |
| `medium` | 常规思考 | `medium` | 日常编码、文件操作 |
| `high` | 深度推理 | `high` | 复杂调试、架构设计 |
| `xhigh` | 极深推理 | `xhigh` | 多步推理、数学证明 |
| `max` | 最大预算 | `max` | 关键决策、不可逆操作 |

不加 `none`（关闭思考）和 `ultra`（与 max 重叠）。

### 2.2 存储位置

写入 OMP 的 `models.yml` 对应模型条目：

```yaml
- model_id: claude-sonnet-4-20250514
  provider: anthropic
  reasoning_effort: high  # 新增字段
```

### 2.3 UI 位置

在模型选择器旁增加 thinking effort 指示器：

1. **对话顶栏模型徽章**：点击展开面板，包含 effort 滑块
2. **设置 → 模型**：每个模型条目旁有 effort 下拉
3. **对话输入区**：快捷切换按钮（类似 ccswitch 的做法）

### 2.4 默认值

- 新模型默认 `medium`
- 用户可 per-model 覆盖
- 会话内临时切换不写入配置（只影响当前会话）

## 三、数据流

```
UI 选择 effort
  → bridge/set_model_effort(model_id, effort)
    → Tauri command
      → 读取 models.yml（serde_yml）
      → 更新对应模型的 reasoning_effort 字段
      → 写回 models.yml（合并写入，保留未知字段）
      → 通知 OMP 重新加载配置
```

会话内临时切换：

```
UI 临时切换
  → store 保存 session_effort_override
    → 会话启动时注入 system prompt 附加指令
    → 不修改 models.yml
```

## 四、文件归属

| 文件 | 改动 |
|------|------|
| `apps/desktop/src/features/model/ui/effort-selector.tsx` | 新增：effort 选择器组件 |
| `apps/desktop/src/features/model/model/effort-store.ts` | 新增：会话级 effort 覆盖 store |
| `apps/desktop/src/bridge/models.ts` | 新增：`setModelEffort()` |
| `apps/desktop/src-tauri/src/commands/models.rs` | 新增：`set_model_effort` 命令 |
| `crates/runtime-omp/src/providers.rs` | 修改：写入 models.yml 时包含 reasoning_effort |

## 五、不做的事

- 不做 Ultrathink / Ultracode（magpie 特有，需 prompt 前缀 hack）
- 不做 per-task 自动调节（Phase 2 的 Context Compiler 再考虑）
- 不做 effort 可视化图表（无数据支撑时不展示）

## 六、验收标准

1. 用户可在模型选择器旁切换 thinking effort
2. 选择后写入 models.yml，新会话使用新值
3. 会话内临时切换不影响全局配置
4. OMP 实际请求携带正确的 effort 参数
