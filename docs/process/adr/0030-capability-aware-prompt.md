# ADR-0030 能力感知的系统提示词组合

> 2026-12-13 更新。会话模板、注入时机与证据展示以 [ADR-0031](0031-session-prompt-and-evidence.md) 为准。

- **状态**：已采纳
- **日期**：2026-12-11

## 背景

安装第三方能力（Skill / MCP / CLI）不等于完成集成。只暴露工具时，模型常常忽略已安装的能力，或者假装自己能直接访问网页。MINDS 需要一层与 Runtime 无关的能力认知与路由规则。

## 决策

1. 新增 crate `minds-capability`（纯 Rust，不依赖 tauri / OMP）：`Manifest`（id、类型、触发词、工具名、Policy）、`Registry`、`Status`。
2. **Ready 门槛**：`Installed → Verifying → Ready` 必须依次通过四项检查：真实安装、工具可用、Runtime 可加载、一次真实只读测试。任一失败记为 `Failed`。只点了安装按钮不会注入任何内容。
3. **用户偏好**：用户禁用的能力不会因重装或检查通过而自动启用；重新启用后要重新验证。用户主动安装的能力排在前面。
4. **分层**：
   - Layer 0：`_base.md` 核心规则（已有，ADR-0019）。
   - Layer 1：`compose_policy_layer`，列出所有 Ready 能力的用途、优先使用、不要使用、需确认的操作；没有 Ready 能力时为空串，启动前缀保持字节不变。
   - Layer 2：`task_hints`，只给本次任务触发词命中的能力注入区别、调用方式和失败降级。
   - Layer 3/4：Skill 正文和工具 Schema 仍由 Runtime 加载，本 ADR 不改。
5. **投递（Runtime Prompt Adapter）**：OMP 下 Layer 1 随 `--append-system-prompt` 在启动时注入；Layer 2 以 `<minds-capability-hints source="host" trust="host">` 块前置到用户提示词。
6. **不可信文本**：清单文本去掉 `<`、`>` 和换行，并截断到 300 字符，第三方清单无法伪造标签或改写系统层。
7. 高风险操作仍由 `decide`（ADR-0018）把关，Policy 里的 consent 只是提示，不能代替授权。

## 后果

- **限制（已记录）**：`--append-system-prompt` 只在启动时生效，能力变为 Ready 后需要新会话才会进入 Layer 1；Layer 2 是标明来源的宿主块，不冒充系统提示词。
- 触发词是规则匹配，召回有限；“模型是否真的优先使用”要靠 ADR-0022 的端到端基线验证。
- 内置了 ego(lite)、AnySearch、Context7 三份 Policy；安装、检测和真实测试流程（能力中心 UI、Provider 探测）另行实现。

## 备选方案

- 把 Policy 写进 OMP 专用提示词文件：违反 Runtime 无关的要求，否决。
- 把所有能力全量注入：上下文膨胀，干扰无关任务，否决。
