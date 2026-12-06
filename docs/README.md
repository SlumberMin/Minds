# Minds 文档

> One Workspace. Many Minds.

## 怎么读

| 你想…                          | 去哪                                  |
| ------------------------------ | ------------------------------------- |
| 了解项目是什么、怎么跑起来     | [根 README](../README.md)             |
| 看三个参考项目的研究结论       | [`research/`](research/)              |
| 理解系统如何组织、目录怎么分类 | [`architecture/`](architecture/)      |
| 看设计语言与 token             | [`design/`](design/)                  |
| 看迁移计划、决策记录、工作日志 | [`process/`](process/)                |
| 作为 AI 助手在本仓库工作       | [AGENTS.md](../AGENTS.md)             |
| 提交代码前要知道的规范         | [CONTRIBUTING.md](../CONTRIBUTING.md) |

## 目录

### `research/` 研究结论

| 文档                                                        | 内容                                                 |
| ----------------------------------------------------------- | ---------------------------------------------------- |
| [01 Oh My Pi Runtime 分析](research/01-oh-my-pi-runtime.md) | 架构、四个入口、RPC 协议、状态资产、官方 Rust 客户端 |
| [02 omp GUI 分析](research/02-omp-gui.md)                   | 技术栈、sidecar 集成、核心功能、工程质量             |
| [03 OMP Studio 分析](research/03-omp-studio.md)             | 技术栈、打补丁的 Runtime、工作区与交互设计           |
| [04 三项目对照](research/04-comparison-and-reuse.md)        | 技术栈对照、功能对照表、复用决策、迁移成本           |
| [05 技术债务与风险](research/05-tech-debt-and-risks.md)     | 继承债务、平台风险、目标栈风险、规范                 |

### `architecture/` 架构

| 文档                                                    | 内容                                             |
| ------------------------------------------------------- | ------------------------------------------------ |
| [架构总览](architecture/README.md)                      | 分层、依赖方向、目录分类规范、进程模型、IPC 约定 |
| [Runtime Adapter 设计](architecture/runtime-adapter.md) | 抽象层、OMP 适配器、审批分类、能力协商           |

### `design/` 设计

| 文档                             | 内容                                                       |
| -------------------------------- | ---------------------------------------------------------- |
| [设计语言总纲](design/README.md) | 原则、色彩、排版、Glass 分层与降级、动效、主题、token 模型 |

### `process/` 过程记录

| 文档                                  | 内容                                 |
| ------------------------------------- | ------------------------------------ |
| [迁移计划](process/migration-plan.md) | 分阶段、可执行；含前置条件与退出标准 |
| [ADR 索引](process/adr/README.md)     | 架构决策记录                         |
| [工作日志](process/work-log.md)       | 按日记录做了什么、发现了什么         |

## 约定

- 文档语言：中文；代码、标识符、命令保持原文。
- 文档只写长期有效的内容。临时状态写入工作日志，不写进架构文档。
- 改动架构时，同步更新 `architecture/` 下对应文档。
- 研究结论标注核实方式：**✔** 表示已直接阅读源码或官方文档核实。
