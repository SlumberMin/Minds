# ADR-0003 以 omp GUI 为渐进迁移基线，OMP Studio 为设计参考

- **状态**：提议（随迁移计划一并确认）
- **日期**：2026-12-06

## 背景

两个参考项目技术栈不同：omp GUI 是 Electron + React 19 + Tailwind v4 + Zustand + Bun；OMP Studio 是 Electron + React 19 + 手写 CSS + npm。迁移成本需要先评估，不应为统一代码风格而重写成熟模块。

## 决策

1. **代码基线取 omp GUI**：前端栈与目标几乎重合，Runtime 集成走的就是官方 RPC。
   - 渲染层纯逻辑按需**直接复用**（连同测试）；
   - 主进程行为**移植为 Rust**；
   - 不移植其自研 RPC 传输层（由官方 Rust 客户端替代）。
2. **设计参考取 OMP Studio**：无路径工作区 read model、Runtime fail-closed 分类、固定 IPC 通道、审批回执防重、交互卡片队列。
3. **不搬任何一方的视觉**：UI 按 Minds 设计语言重建。
4. 复用他方代码时保留 MIT 版权声明，登记到 `THIRD-PARTY-NOTICES`。

## 依据

见 [三项目对照](../../research/04-comparison-and-reuse.md) §5、§6。

## 后果

- 前端迁移成本低；Host 层为中等成本；设计实现是主要的新增工作。
- 两套参考代码的已知债务（手工镜像协议、文本契约、多语言镜像、巨型文件、平铺目录）在搬运时逐项规避，见 [技术债务清单](../../research/05-tech-debt-and-risks.md)。

## 备选方案

- 以 OMP Studio 为代码基线：其 Runtime 依赖打补丁的私有模式，Host 与 OMP 私有结构耦合深，栈差异更大。不采用。
- 推倒重写：违背"不要从零开始"的最高优先级。
