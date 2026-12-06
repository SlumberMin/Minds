# 持久执行：Temporal · DBOS · LangGraph

> Agent 长任务的核心难题是：**中途崩溃、等待审批、进程重启之后，工作还在不在？**
> 这一篇对比三种"持久执行"路线。它们不是 Agent 框架，而是**让程序不丢状态**的基础设施。
>
> 证据等级：【公开】官方 README / 文档；部分【本机】已克隆核实结构。

---

## 一、为什么 Agent 需要"持久执行"

一个 Agent 回合的真实结构是：

```
思考 → 调工具 → 等结果 → 可能等待用户审批 → 再思考 → …（可能几十步，跨几分钟到几小时）
```

朴素实现的问题：

| 场景                   | 朴素实现的后果                                                  |
| ---------------------- | --------------------------------------------------------------- |
| 进程崩溃               | 所有中间步骤丢失，只能从头再来                                  |
| 等待审批 3 小时        | 进程必须一直活着，否则状态没了                                  |
| 工具已执行但结果未落盘 | 重试会重复副作用（见 [dsh-pilot 的"不静默重试"](dsh-pilot.md)） |
| 部署新版本             | 运行中的任务被迫中断                                            |

这正是 Minds 的 Phase 5（自动化工作流）绕不开的问题。三种路线各有取舍。

---

## 二、Temporal：外部编排服务器

> `temporalio/temporal` · MIT · 【本机】已克隆

### 2.1 核心模型

| 概念                          | 含义                                                          |
| ----------------------------- | ------------------------------------------------------------- |
| **Workflow**                  | 应用逻辑单元，由服务器负责容错与重试                          |
| **Activity**                  | 有副作用的具体操作（调 API、写文件）                          |
| **Worker**                    | 执行 Workflow / Activity 的进程                               |
| **事件历史（Event History）** | 服务器记录每一步，用于崩溃后重放                              |
| **确定性（Determinism）**     | Workflow 代码必须可重放：同样的历史输入必须产生同样的命令序列 |

### 2.2 关键约束：Workflow 必须确定性

这是 Temporal 最反直觉、也最重要的一点。

因为恢复的方式是**重放事件历史**：服务器把历史事件喂给 Workflow 代码，让它重新"走一遍"到崩溃前的状态。如果 Workflow 代码里有 `Date.now()`、随机数、直接网络请求，重放就会产生不同结果，状态就错乱。

所以规则是：

- **Workflow 里只做编排**（分支、循环、等待）；
- **一切副作用放进 Activity**（或 `SideEffect` / `Workflow.now()` 这类确定性包装）；
- 版本升级 Workflow 代码要处理"旧历史 + 新代码"的兼容。

### 2.3 对 Minds 的启示

| 结论                               | 说明                                                                  |
| ---------------------------------- | --------------------------------------------------------------------- |
| **确定性重放**是恢复的代价         | 若 Minds 自建工作流，要决定：重放（Temporal 式）还是检查点（DBOS 式） |
| 服务器 + Worker 是重量级           | 桌面应用不适合内置一个 Temporal Server                                |
| 但它证明了"工作流必须与副作用分离" | 这条原则与 Runtime Adapter 的"领域事件 vs 原始帧"同构                 |

> **Minds 不采用 Temporal**：它需要独立服务器、集群运维，与桌面应用形态冲突。但它给出的"**编排与副作用分离**"原则必须遵守。

---

## 三、DBOS：Postgres 库，无编排服务器

> `dbos-inc/dbos-transact-ts` · npm `@dbos-inc/dbos-sdk` · 【本机】已克隆 + 【公开】

### 3.1 核心主张

> "durable workflows built on top of Postgres… **entirely contained in this open-source library**, with **no separate orchestrator or task queue** to run."

它把状态**checkpoint 到 Postgres**：崩溃后从**最后一个完成的 step** 恢复。

### 3.2 编程模型（比 Temporal 轻得多）

```ts
import { DBOS } from "@dbos-inc/dbos-sdk";

DBOS.registerWorkflow(workflowFunction); // 注册普通函数为 workflow
DBOS.runStep(stepOne); // 带检查点的 step
DBOS.startWorkflow(taskWorkflow, { queueName })(task);
DBOS.sleep(timeToSleep); // 持久化 sleep
DBOS.recv<string>(PAYMENT_STATUS, timeout); // 等待通知（带超时）
await DBOS.launch(); // 先 launch，再 registerQueue / applySchedules
```

注意：**没有装饰器**，就是注册普通函数。恢复靠"step 级检查点"，不需要重放整个 Workflow。

### 3.3 与 Temporal 的差别（官方原话）

|        | DBOS                        | Temporal                                    |
| ------ | --------------------------- | ------------------------------------------- |
| 实现   | **轻量库，状态在 Postgres** | **外部编排服务器**                          |
| 改造量 | 装库、连 Postgres、注册函数 | 把逻辑搬进 worker，配服务器，用 client 访问 |
| 适用   | 已有 Postgres、想要最小改动 | 不想用 Postgres、或语言/规模有特殊需求      |

### 3.4 对 Minds 的启示

| 结论                                         | 落点                                                   |
| -------------------------------------------- | ------------------------------------------------------ |
| **检查点式恢复比重放式更贴合桌面应用**       | Phase 5 工作流引擎的默认模型                           |
| 复用已有的 SQLite/Postgres，而不是引入新服务 | `crates` 侧用 SQLite 存 step 状态                      |
| `DBOS.recv(timeout)` 正好对应"等待审批"      | 审批挂起应当是**持久化等待**，不是内存里挂一个 Promise |
| 持久化 sleep / 定时                          | 自动化工作流的定时触发                                 |

> **这是本轮对 Minds 最实用的发现之一**：审批等待、长步骤、定时任务，都可以用"检查点 + 持久化等待"实现，不需要重量级编排器。

---

## 四、LangGraph：图式编排 + 状态检查点

> `langchain-ai/langgraph` · MIT · 【本机】已克隆

### 4.1 定位

> "Low-level orchestration framework for building **stateful** agents…core infrastructure for any **long-running, stateful workflow or agent**."

它把 Agent 建模为**图**：节点是步骤，边是转移，共享一个状态对象（接口灵感来自 NetworkX）。

### 4.2 三个关键能力

| 能力                     | 说明                                                                                                                 |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| **Durable execution**    | "persist through failures and can run for extended periods, automatically resuming from exactly where they left off" |
| **Comprehensive memory** | 短期工作记忆 + 跨会话长期记忆                                                                                        |
| **Human-in-the-loop**    | "inspecting and modifying agent state at any point during execution"                                                 |

> 注意：README 没有写 `checkpointer` / `interrupt` 这些 API 名，它们在文档里。不要凭印象引用。

### 4.3 它与 LangChain 的关系

> "built by LangChain Inc…but **can be used without LangChain**."

这一句很重要：LangGraph 已经从 LangChain 里独立出来，是更底层的编排层。

### 4.4 对 Minds 的启示

| 结论                                                      | 落点                           |
| --------------------------------------------------------- | ------------------------------ |
| **图式编排**（节点 + 边 + 共享状态）比线性 DSL 更表达力强 | 工作流 DSL 设计参考            |
| Human-in-the-loop 是"检查并修改状态"，不只是"点同意"      | 审批 UI 应能展示并编辑中间状态 |
| 不与 LangChain 绑定                                       | 印证"编排层应独立于模型层"     |

> **Minds 不引入 LangGraph**（Python 生态、与 OMP 的 TS/Rust 栈不符），但**图式编排 + 状态检查点 + 可检查可修改的中间状态**这三个语义要吸收。

---

## 五、三条路线的取舍

| 维度         | Temporal                      | DBOS                 | LangGraph                     |
| ------------ | ----------------------------- | -------------------- | ----------------------------- |
| 形态         | 外部服务器 + SDK              | **纯库**             | 库                            |
| 状态存储     | 服务器内部                    | **Postgres**         | 自带 checkpointer（可换后端） |
| 恢复方式     | 事件历史重放                  | **step 检查点**      | 检查点                        |
| 确定性要求   | **强**（Workflow 必须可重放） | 弱（只需 step 幂等） | 弱                            |
| 运维成本     | 高                            | **低**               | 低                            |
| 适合桌面应用 | 否                            | **是**               | 是（但 Python）               |

### 对 Minds 的建议

**默认采用 DBOS 的模型**（检查点 + 持久化等待 + 无需编排服务器），原因：

1. 桌面应用不适合内置服务器；
2. 已有 SQLite，天然满足"状态在本地库"；
3. 审批等待用"持久化 recv + 超时"实现，比内存 Promise 可靠得多；
4. 不需要 Workflow 确定性重放这种高门槛约束。

同时吸收：

- Temporal 的**编排与副作用分离**；
- LangGraph 的**图式编排 + 可检查可修改的中间状态**。

### 需要写进 ADR 的决策

| 问题           | 建议                                               |
| -------------- | -------------------------------------------------- |
| 工作流恢复模型 | 检查点式（DBOS 式），不做确定性重放                |
| 状态存储       | 本地 SQLite（Minds 自己的数据目录，不碰 `~/.omp`） |
| 审批挂起       | 持久化等待 + 超时 + 恢复后重新评估，而不是内存挂起 |
| 部署升级       | 已运行的工作流必须能跨版本恢复（step 定义要稳定）  |
