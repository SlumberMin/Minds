# 22 · 性能优化方案

> 2026-12-10 · 基于 Phase 0 审计报告（§5 架构问题 + §8 性能问题）和 Phase 1 技术对照表，制定可度量的性能优化计划。
> 核心原则：**先测量，再优化。** 所有优化项必须有基线数据和目标指标，不做无数据的推测性优化。

---

## 1. 现状总结

### 1.1 已知的性能风险点（Phase 0 审计）

| 风险                      | 位置                           | 当前行为                               | 影响条件                 |
| ------------------------- | ------------------------------ | -------------------------------------- | ------------------------ |
| 消息列表未虚拟化          | `features/conversation/`       | 全量渲染所有消息                       | 长对话（>200 条消息）    |
| 文件树未虚拟化            | `features/workspace/`          | 全量渲染，有懒加载                     | 大项目（>5000 文件）     |
| conversation reducer O(n) | `features/conversation/model/` | 每次事件 `slice()` + spread 创建新数组 | 高频事件 + 大 transcript |
| 响应式布局缺失            | 全局 CSS                       | 仅 8 处 `@media`                       | 小窗口、多 DPI           |
| 流式 Markdown 解析        | `features/conversation/`       | 自定义零依赖解析器                     | 大文档（>1000 行）       |

### 1.2 已做的优化（不需再投入）

| 优化               | 状态                        |
| ------------------ | --------------------------- |
| Entry chunk 优化   | Monaco + xterm 已 lazy-load |
| 设计 token CI 门禁 | 无裸色值、无 token 漂移     |
| 文件树懒加载       | 目录按需展开                |
| 会话全文检索       | 扫描式，8ms（2.13）         |

### 1.3 缺失的基线数据

**当前无任何性能 profiling 数据。** 所有"性能问题"都是架构层面的推测。第一步必须是建立测量基础设施。

---

## 2. 测量基础设施（前置任务）

### 2.1 前端性能测量

**工具选择：** React DevTools Profiler + Chrome Performance（webview 调试模式）

**实施：**

1. 在 `apps/desktop/src/lib/` 新增 `performance-monitor.ts`：
   - 封装 `performance.mark()` / `performance.measure()` 调用
   - 提供 `measureRender(name, fn)` 高阶函数，记录组件渲染耗时
   - 提供 `measureReducer(name, fn)` 记录 reducer 执行耗时

2. 关键测量点：

| 测量点               | 指标                   | 方法                                                                           |
| -------------------- | ---------------------- | ------------------------------------------------------------------------------ |
| 应用启动             | 窗口出现到首次可交互   | `performance.mark('app-start')` → `performance.mark('interactive')`            |
| 会话切换             | 点击到消息渲染完成     | `performance.mark('session-switch')` → `performance.mark('messages-rendered')` |
| 消息列表渲染         | 消息数 vs 渲染时间     | 在 conversation-view 的 `useEffect` 中测量                                     |
| 流式消息             | 每 token 渲染耗时      | 在 streaming markdown 的更新回调中测量                                         |
| conversation reducer | 每次事件处理耗时       | 在 reducer 入口/出口打点                                                       |
| 文件树展开           | 目录节点数 vs 渲染时间 | 在 file-tree 组件中测量                                                        |

3. 开发模式下在控制台输出性能摘要（仅 `import.meta.env.DEV`）：

```
[perf] session-switch: 45ms (234 messages)
[perf] reducer: 2.3ms avg (last 100 events)
[perf] message-list render: 38ms (234 items)
```

### 2.2 Rust 性能测量

**工具选择：** `tracing` crate + `cargo flamegraph`（已有 profiling 编译配置）

**实施：**

1. 在 `crates/runtime/src/` 关键路径添加 `tracing::instrument`：
   - `Supervisor::tick()`
   - `EventPump::pump()`
   - `ApprovalEngine::evaluate()`
   - 会话索引扫描

2. 测量点：

| 测量点      | 指标                  | 方法                              |
| ----------- | --------------------- | --------------------------------- |
| 事件泵延迟  | 事件到达 → 转发到前端 | `tracing::instrument` + histogram |
| 审批求值    | 规则匹配耗时          | `tracing::instrument`             |
| 会话索引    | 扫描耗时 vs 会话数    | `tracing::instrument`             |
| SQLite 查询 | Trace / 审计查询耗时  | `rusqlite` 的 `progress_handler`  |

### 2.3 内存测量

**工具：** Chrome DevTools Memory（webview 调试）+ `tracing_allocations`（Rust 侧）

**方法：**

1. 启动应用，执行 30 分钟典型操作（对话、切换会话、打开/关闭面板）
2. 拍摄 Heap Snapshot，对比 T+0 和 T+30
3. 关注：DOM 节点数、事件监听器数、Zustand store 大小

---

## 3. 优化项

### 3.1 消息列表虚拟化（优先级：P1）

**问题：** 长对话全量渲染，每条消息含 Markdown 解析 + 工具调用卡片 + 交互组件。

**目标指标：**

- 1000 条消息对话，滚动帧率 ≥ 55fps
- 会话切换渲染时间 ≤ 100ms（不论消息数）
- 内存占用：虚拟窗口内最多 ~30 个 DOM 节点

**方案：**

采用 `@tanstack/react-virtual`，按 assistant-ui 验证过的**行级虚拟化**模式（非消息级）：

```
消息 1 (user)              → 1 行 "message"
消息 2 (assistant)         → 3 行 "part"（reasoning + tool-call + text）
消息 3 (user)              → 1 行 "message"
...
```

**关键实现细节：**

1. **行选择器**（`features/conversation/model/row-selector.ts`）：
   - 将消息列表扁平化为行数组
   - user / system 消息 → 1 个 `"message"` 行
   - assistant 消息 → 每个顶层 Part 分组为 1 个 `"part"` 行
   - 回合结束 → 1 个 `"turn-end"` 行

2. **Padding spacer**（非绝对定位）：
   - 使用 `padding-top` / `padding-bottom` 模拟滚动空间
   - 保持 `position: sticky` 可用（日期分隔符、工具栏）

3. **自动滚动集成**：
   - 新内容流入时自动滚动到底部（仅当用户未手动上滚）
   - 展开折叠时暂停自动滚动
   - 滚回底部时恢复

4. **动态高度测量**：
   - 使用 `measureElement` 回调获取实际行高
   - 缓存测量结果（相同内容的行高度可复用）
   - 流式消息行需要持续更新高度

**依赖：** `@tanstack/react-virtual`（~15KB gzipped）

**风险：**

- 流式 Markdown 行的高度不断变化 → 需要频繁重新测量，可能影响性能
- 缓解：流式行使用 `content-visibility: auto` 作为补充，限制重绘范围

**测试：**

- 基准：生成 100 / 500 / 1000 / 5000 条消息的测试对话
- 断言：渲染时间、滚动帧率、内存占用

### 3.2 文件树虚拟化（优先级：P2）

**问题：** 大项目（>5000 文件）全量渲染可能卡顿。已有懒加载（目录按需展开），但展开后的大目录仍全量渲染。

**目标指标：**

- 10000 节点的文件树，展开/折叠响应时间 ≤ 50ms
- 滚动帧率 ≥ 55fps

**方案：**

分两步：

**第一步（低成本）：** 对已展开的大目录使用虚拟滚动

```typescript
// features/workspace/ui/file-tree-virtual.tsx
// 对单个目录的直接子节点使用 @tanstack/react-virtual
// 树的全局结构仍用真实 DOM（保持缩进、展开/折叠动画）
// 只有单个目录内的子节点列表使用虚拟化
```

**第二步（如果第一步不够）：** 完全虚拟化的树

- 将树扁平化为可见行（仅展开的目录的子节点）
- 每行携带缩进级别
- 使用 `@tanstack/react-virtual` 渲染

**风险：**

- 虚拟化的树难以实现拖放（文件拖到特定位置需要知道目标行）
- 缓解：第一步方案保留真实 DOM 结构，拖放不受影响

### 3.3 Conversation Reducer 优化（优先级：P2）

**问题：** 每次事件处理使用 `slice()` / spread 创建新数组，对大 transcript 有 O(n) 开销。

**目标指标：**

- 单事件处理时间 ≤ 1ms（1000 条消息时）
- 无内存泄漏（连续 100 个事件后内存增量 < 10%）

**方案：**

**第一步：测量基线**

在 reducer 入口/出口打点，确认实际开销。可能发现：

- 实际开销可忽略（V8 的结构共享优化可能已经足够）
- 或者确实有瓶颈

**第二步：根据测量结果选择方案**

| 方案                        | 适用场景        | 复杂度 | 收益 |
| --------------------------- | --------------- | ------ | ---- |
| **A. 结构共享**             | 只有尾部变化    | 低     | 中   |
| **B. Immer**                | 频繁中间更新    | 中     | 高   |
| **C. 不可变数据持久化结构** | 超大 transcript | 高     | 高   |

推荐**方案 A**（结构共享）作为首选：

```typescript
// 当前（假设）：
case 'message_added':
  return { ...state, messages: [...state.messages, newMessage] };

// 优化后：
case 'message_added':
  // 如果 messages 已经是不可变的（来自immer或persistent结构），
  // 这里的 spread 只创建新引用，不复制数组
  return { ...state, messages: state.messages.concat(newMessage) };
```

对于流式更新（高频 `token_received` 事件），考虑**节流**：

```typescript
// 将 100ms 内的 token 事件合并为一次 reducer 调用
// 使用 requestAnimationFrame 或 16ms 定时器
```

**风险：**

- Immer 引入新依赖 + 学习成本
- 持久化数据结构（如 `immutable.js`）与现有代码不兼容
- 缓解：先用方案 A，不够再升级

### 3.4 启动时间优化（优先级：P1）

**问题：** 无基线数据。桌面应用的启动体验直接影响用户第一印象。

**目标指标：**

- 冷启动（无预热进程）：≤ 3 秒到首次可交互
- 热启动（有预热进程）：≤ 1.5 秒到首次可交互

**测量方法：**

```rust
// src-tauri/src/main.rs
fn main() {
    performance_mark!("app-start");

    // ... Tauri 初始化 ...

    tauri::Builder::default()
        .setup(|app| {
            performance_mark!("tauri-setup-complete");
            // ...
            Ok(())
        })
        .run(/* ... */);
}
```

```typescript
// apps/desktop/src/app/root.tsx
useEffect(() => {
	performance.mark("react-hydrated");
	performance.measure("startup-total", "app-start", "react-hydrated");
}, []);
```

**可能的瓶颈与优化：**

| 阶段           | 可能的优化                                   | 预期收益 |
| -------------- | -------------------------------------------- | -------- |
| Rust 初始化    | 延迟非关键 crate 初始化（Git、Terminal）     | 中       |
| WebView 加载   | 预编译 JS bundle（Tauri 的 `withGlobalTtp`） | 低       |
| React 首次渲染 | 延迟非关键面板（设置、工作区）               | 高       |
| 字体加载       | 系统字体栈已是最优（无网络字体）             | 无       |
| 设计 token CSS | CSS 变量在 `<head>` 中内联（非外部文件）     | 低       |

**关键策略：** 关键路径只渲染对话视图 + 侧栏骨架。工作区面板、设置面板、Glass overlay 延迟到 `requestIdleCallback` 后加载。

### 3.5 流式 Markdown 优化（优先级：P3）

**问题：** 自定义零依赖解析器（~300 行）在超大文档（>1000 行）时可能成为瓶颈。

**目标指标：**

- 每 token 渲染增量 ≤ 0.5ms
- 1000 行文档完整渲染 ≤ 200ms

**现状评估：**

根据迁移计划 §3.1.1 的记录：

- 解析器只覆盖 CommonMark 子集（段落、标题、围栏代码、扁平列表、管道表格、行内强调/链接）
- 关键优势：**不重复解析稳定前缀**（流式核心）
- 零依赖，可单测

**优化方向：**

1. **`content-visibility: auto`**（P2，低成本）：
   - 对屏外消息添加 `content-visibility: auto` + `contain-intrinsic-size`
   - 浏览器跳过屏外消息的布局和绘制
   - 与虚拟化互补：虚拟化减少 DOM 节点，`content-visibility` 减少绘制

2. **Web Worker 解析**（P3，仅在测量确认瓶颈后）：
   - 将 Markdown 解析移到 Worker 线程
   - 主线程只负责渲染
   - 增加消息传递开销，仅在大文档时收益明显

3. **增量 DOM 更新**（P3）：
   - 当前每次 token 到达都触发 React re-render
   - 可以考虑直接操作 DOM（`dangerouslySetInnerHTML` 的增量版本）
   - 风险高（绕过 React 协调），仅在测量确认瓶颈后考虑

### 3.6 内存优化（优先级：P2）

**问题：** 无基线数据。长会话（数小时）可能出现内存泄漏。

**目标指标：**

- 30 分钟典型操作后内存增量 ≤ 20MB
- DOM 节点数稳定（不随时间增长）
- 事件监听器数稳定

**常见泄漏源排查：**

| 泄漏源             | 排查方法                            | 修复                     |
| ------------------ | ----------------------------------- | ------------------------ |
| 未清理的事件监听器 | Chrome DevTools → Event Listeners   | `useEffect` 返回 cleanup |
| 分离的 DOM 节点    | Chrome DevTools → Detached Elements | 检查 ref 持有            |
| Zustand store 膨胀 | Redux DevTools（兼容 Zustand）      | 检查 store 是否无限增长  |
| 会话历史未清理     | 内存快照对比                        | 切换会话时清理旧会话数据 |
| Monaco 编辑器实例  | 检查 `editor.dispose()` 调用        | 确保组件卸载时释放       |
| xterm 终端实例     | 检查 `terminal.dispose()` 调用      | 确保组件卸载时释放       |

**实施：**

1. 添加 `performance-monitor.ts` 的内存追踪模块：
   - 每 60 秒采样 `performance.memory`（如可用）
   - 记录 DOM 节点数（`document.querySelectorAll('*').length`）
   - 开发模式下在控制台输出趋势

2. 在 CI 中添加内存泄漏冒烟测试：
   - 打开应用 → 执行 50 次会话切换 → 拍摄内存快照
   - 对比初始和最终快照的 DOM 节点数
   - 断言增量 ≤ 5%

---

## 4. 优化优先级排序

| 优先级 | 项目                       | 工作量 | 预期收益             | 前置条件                       |
| ------ | -------------------------- | ------ | -------------------- | ------------------------------ |
| **P0** | 测量基础设施               | 低     | 所有后续优化的前提   | 无                             |
| **P1** | 消息列表虚拟化             | 高     | 解决最大已知性能问题 | `@tanstack/react-virtual` 依赖 |
| **P1** | 启动时间优化               | 中     | 用户第一印象         | 测量基线                       |
| **P2** | 文件树虚拟化               | 中     | 大项目体验           | 测量确认瓶颈                   |
| **P2** | conversation reducer       | 中     | 高频事件性能         | 测量确认瓶颈                   |
| **P2** | 内存优化                   | 中     | 长时间稳定性         | 测量基线                       |
| **P2** | `content-visibility: auto` | 低     | 屏外消息性能         | 无                             |
| **P3** | 流式 Markdown Worker       | 高     | 大文档性能           | 测量确认瓶颈                   |
| **P3** | 增量 DOM 更新              | 高     | 极端场景             | 测量确认瓶颈                   |

---

## 5. 响应式布局（独立于性能，但属设计-代码差距）

Phase 0 审计发现设计文档定义了 4 个断点但代码几乎无 `@media`。虽然不完全是性能问题，但响应式布局影响渲染效率（不必要的布局计算）。

### 5.1 断点定义（来自设计文档）

| 断点名    | 宽度        | 目标设备            |
| --------- | ----------- | ------------------- |
| `wide`    | ≥ 1440px    | 大屏桌面            |
| `default` | 1200–1439px | 标准桌面            |
| `compact` | 960–1199px  | 小窗口 / 分屏       |
| `min`     | < 960px     | 最小窗口 / 低分辨率 |

### 5.2 实施策略

1. 在 `packages/ui/` 中定义 CSS 自定义媒体查询：

```css
/* packages/ui/src/styles/breakpoints.css */
@custom-media --wide (width >= 1440px);
@custom-media --default (width >= 1200px);
@custom-media --compact (width >= 960px);
@custom-media --min (width < 960px);
```

2. 逐组件适配（按优先级）：
   - 对话视图（最常用）：compact 下隐藏工作区面板
   - 侧栏：compact 下可折叠
   - 设置面板：compact 下全屏显示
   - 命令面板：min 下全宽

3. 验收标准：
   - 4 个断点下所有页面可用（不要求完美，但不能溢出或不可操作）
   - 窗口 resize 时无布局闪烁
   - 键盘导航在所有断点下可用

---

## 6. 实施时间线

```
Week 1-2:  测量基础设施 + 基线数据采集
           ├── performance-monitor.ts
           ├── Rust tracing 埋点
           └── 基线数据记录

Week 3-4:  消息列表虚拟化（P1）
           ├── 行选择器实现
           ├── @tanstack/react-virtual 集成
           ├── 自动滚动适配
           └── 性能验证

Week 5-6:  启动时间优化（P1）+ content-visibility（P2）
           ├── 启动关键路径分析
           ├── 延迟加载非关键面板
           └── content-visibility 全局应用

Week 7-8:  conversation reducer（P2）+ 内存优化（P2）
           ├── reducer 测量 + 优化
           ├── 泄漏排查
           └── CI 冒烟测试

Week 9-10: 文件树虚拟化（P2）+ 响应式布局
           ├── 目录级虚拟滚动
           └── 4 断点适配
```

---

## 7. 风险与缓解

| 风险                                         | 概率 | 影响 | 缓解                                                 |
| -------------------------------------------- | ---- | ---- | ---------------------------------------------------- |
| 虚拟化后流式消息高度频繁变化导致抖动         | 中   | 高   | 流式行使用 `content-visibility: auto` + 节流高度更新 |
| `@tanstack/react-virtual` 与 sticky 元素冲突 | 低   | 中   | padding spacer 模式已验证兼容（assistant-ui 先例）   |
| 测量基础设施本身影响性能                     | 低   | 低   | 生产构建中完全移除（`import.meta.env.DEV` 守卫）     |
| 响应式布局引入大量 CSS 复杂度                | 中   | 中   | 使用 CSS 自定义媒体查询，集中管理断点                |
| 优化后回归（后续开发引入性能退化）           | 中   | 高   | CI 性能冒烟测试 + 性能预算                           |

---

## 8. 性能预算

为防止优化成果被后续开发侵蚀，建立性能预算：

| 指标                    | 预算            | 检查时机        |
| ----------------------- | --------------- | --------------- |
| 消息列表渲染（1000 条） | ≤ 100ms         | PR 合并前（CI） |
| 会话切换                | ≤ 150ms         | PR 合并前（CI） |
| Entry chunk 大小        | ≤ 300KB gzipped | 每次提交        |
| 总 bundle 大小          | ≤ 2MB gzipped   | 每次提交        |
| DOM 节点数（稳态）      | ≤ 2000          | CI 冒烟测试     |
| 应用启动（冷）          | ≤ 3s            | 发布前          |

CI 检查方式：在 `bun run check:all` 中新增 `perf` 作业，运行性能冒烟测试并对比预算。
