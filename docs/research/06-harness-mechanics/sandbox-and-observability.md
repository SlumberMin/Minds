# 沙箱与可观测性：E2B · Daytona · Langfuse · Phoenix · OpenLLMetry

> 两组基础设施，合在一篇：
>
> | 组           | 解决的问题                           | 项目                                          |
> | ------------ | ------------------------------------ | --------------------------------------------- |
> | **沙箱**     | Agent 生成的代码去哪跑才安全         | E2B、Daytona、（另见 [Cua](computer-use.md)） |
> | **可观测性** | Agent 花了多少钱、哪步慢、为什么失败 | Langfuse、Phoenix、OpenLLMetry                |
>
> 证据等级：【本机】已克隆；【公开】README / 文档。

---

# 一、沙箱

## 1.1 E2B

> `e2b-dev/E2B` · 【本机】已克隆

### 定位

> "open-source infrastructure that allows you to run **AI-generated code in secure isolated sandboxes** in the cloud."

关键：**云端沙箱 + SDK 控制**（`e2b` npm / PyPI）。启动和控制都通过 SDK，而不是自己管容器。

### 对 Minds 的价值

| 结论                     | 说明                                                                 |
| ------------------------ | -------------------------------------------------------------------- |
| 代码执行必须隔离         | OMP 已经有 `eval`（Python/Bun worker），但那是**本机进程**，不是沙箱 |
| 云端沙箱适合"不可信代码" | 用户让 Agent 跑陌生脚本时，本机执行风险高                            |
| SDK 化的沙箱生命周期     | 启动/暂停/销毁都应是 API                                             |

> **Minds 的取舍**：默认用 OMP 的本机执行（快、能访问工作区）；对"高风险代码"提供可选的隔离执行。E2B 是可选后端，不是默认。

## 1.2 Daytona ⚠️ 已停止维护

> `daytonaio/daytona` · **仓库已不再维护**（2026 年 6 月起核心开发转入私有代码库）

README 顶部警告：

> **This repository is no longer maintained.** As of June 2026, Daytona's core development has moved to a private codebase. This repository will receive no further updates, fixes, or releases.

记录这条的原因与 [Reasonix](ecosystem-and-multi-runtime.md#三已停止维护reasonix) 相同：**它有相当的知名度，但已不可依赖**。这是本次调研中**第二个**停止维护的项目。

> 对 Minds：再次印证 [07 的 E16](07-mechanisms-to-adopt.md)——**依赖选型先看维护状态**。

## 1.3 沙箱组的共同结论

| 结论                                             | 优先级             |
| ------------------------------------------------ | ------------------ |
| 代码执行要区分"可信（工作区）"与"不可信（沙箱）" | P2                 |
| 沙箱后端应可插拔（本机 / 容器 / 云）             | P2                 |
| 引入前必须核实维护状态（Daytona 已停）           | **P0**（选型纪律） |

---

# 二、可观测性

## 2.1 Langfuse

> `langfuse/langfuse` · MIT（`ee` 目录除外）· 【公开】

### 定位

> "open source AI engineering platform" for "agent evals and observability"

能力面：

| 能力                         | 说明                                                                      |
| ---------------------------- | ------------------------------------------------------------------------- |
| **AI Observability**         | 追踪 LLM 调用 + 检索 / embedding / agent 动作；**Built on OpenTelemetry** |
| **Topics（beta）**           | 把生产 trace 聚成主题：Intent / Sentiment / Outcome / Issues              |
| **Prompt Management**        | 提示词版本控制 + 服务端/客户端缓存（迭代不加延迟）+ Playground            |
| **Skill Management（beta）** | 版本化 `SKILL.md` 定义的技能                                              |
| **Evaluations**              | LLM-as-a-judge、代码评估器、用户反馈、人工标注                            |
| **AI Gateway（beta）**       | 单一端点调用模型 Provider，按用户/服务账号分 key，每次调用记录 trace      |
| **Metrics**                  | latency / cost / quality，自定义 dashboard + 告警                         |

### 一个值得注意的细节

它同时提供 **Agent Skill**（`langfuse/skills`）与 **Docs MCP server**（`https://langfuse.com/api/mcp`）。也就是说：**可观测性平台自己也按"Agent 可消费"的方式分发能力**。这与 context7、ego-lite 的做法一致。

## 2.2 Arize Phoenix

> `Arize-ai/phoenix` · **Elastic License 2.0**（注意：不是 MIT）· 【本机】已克隆

### 定位

> "Arize's open-source AI observability platform designed for **experimentation, evaluation, and troubleshooting**"，vendor 与 language 无关。

能力：Tracing（OTel）、Evaluation、Datasets（版本化）、Experiments、Playground/Prompt Management、**PXI**（内置的 AI 工程 agent，用于调试 trace）、**Remote MCP Server**（`/mcp` 端点，可查询 trace / dataset / experiment）。

### OpenTelemetry 分层

- `arize-phoenix-otel`（Py）/ `@arizeai/phoenix-otel`（TS）：OTel 原语的轻封装 + Phoenix 默认值；
- **OpenInference**：独立的自动插桩项目，`openinference-instrumentation-openai` / `-langchain` / `-anthropic` / `-mcp` 等；
- 同一套插桩同时用于开源 Phoenix 与托管 Arize AX。

### 许可证提醒

**ELv2 不是开源许可证**。如果 Minds 要嵌入或再分发，必须先评估许可证。这条要记入依赖评审清单。

## 2.3 OpenLLMetry

> `traceloop/openllmetry` · 【本机】已克隆

定位：**"Open-source observability for your LLM application"**，本质是 **OpenTelemetry 的 LLM 语义约定与自动插桩集合**。

它的价值不在产品，而在**标准化**：把 LLM 调用、检索、工具调用映射成标准的 OTel span。这样任何 OTel 后端（Langfuse、Phoenix、Jaeger、Tempo…）都能接。

> 这意味着：**Minds 只要产出标准 OTel span，就能被所有可观测性后端消费**，而不必绑定某一家。这是一个极强的解耦点。

## 2.4 三者的关系

```
Minds / Runtime
      │  产出标准 OTel span（遵循 OpenLLMetry 语义约定）
      ▼
   OTel Collector
      ├──▶ Langfuse（产品化：prompt 管理、eval、dashboard）
      ├──▶ Phoenix（实验、数据集、PXI）
      └──▶ 任意 OTel 后端（Jaeger / Tempo / …）
```

**关键判断**：**不要选边站，要产标准数据**。Minds 应遵循 OpenTelemetry + OpenInference 的语义约定，让用户自己选后端。

---

# 三、对 Minds 的启示

## 3.1 沙箱

| 结论                    | 落点                      | 优先级 |
| ----------------------- | ------------------------- | ------ |
| 可信 / 不可信执行要分开 | 工具执行层（Phase 3）     | P2     |
| 沙箱后端可插拔          | `crates/runtime` 能力抽象 | P2     |
| 选型先查维护状态        | 依赖评审                  | **P0** |

## 3.2 可观测性

| 结论                                                                 | 落点                          | 优先级 |
| -------------------------------------------------------------------- | ----------------------------- | ------ |
| **产出标准 OTel span，不绑定后端**                                   | `crates/telemetry`（Phase 2） | **P1** |
| 成本与缓存归因是核心功能（见 [07 的 D3](07-mechanisms-to-adopt.md)） | 用量面板                      | P1     |
| 提示词/技能版本化                                                    | 管理面（Phase 4）             | P2     |
| trace 要能回答"哪一步慢、哪一步贵、为什么失败"                       | 诊断页                        | P1     |
| ELv2 等非开源许可证要单独评估                                        | 依赖评审                      | P1     |

## 3.3 一条架构原则

**可观测性数据必须是"可导出、可换后端"的标准格式。**

理由：

1. 桌面应用的本地数据属于用户，不能被某个 SaaS 锁定；
2. 不同用户已有不同的可观测性栈（有的用 Langfuse，有的用 Phoenix，有的用公司内部）；
3. OTel 是事实标准，跟随它成本最低。

> 这与 [ADR-0001](../process/adr/0001-integrate-omp-via-official-rpc.md) 的"不破坏用户生态"是同一原则在可观测性上的体现。
