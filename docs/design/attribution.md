# 设计工具与第三方声明

## `scripts/design-lint/`

| 文件                       | 来源                                                                    | 许可                           |
| -------------------------- | ----------------------------------------------------------------------- | ------------------------------ |
| `design-lint.mjs`          | ZCode `design-plugin` v0.8.0（`skills/design/scripts/design-lint.mjs`） | Apache-2.0（上游 Open Design） |
| `design-tokens.mjs`        | 同上                                                                    | Apache-2.0                     |
| `import-design-system.mjs` | 同上                                                                    | Apache-2.0                     |

作用：校验 HTML 文稿中的颜色 / 字族 /（可选）间距是否全部来自设计系统文件，输出到行号。

> 上游解析器不识别 `oklch()` / `oklab()`，而 Minds 的 token 全部是 OKLCH。项目自有的包装 `scripts/design-lint-oklch.mjs` 先把 OKLCH 字面量原地换成等价 hex（行号不变），再调用上述原样模块；`bun run design:lint` 指向该包装。2026-12-13 将 import-design-system.mjs 中的 Tailwind 解析器原样移至 tailwind-theme.mjs。两处均标明来源和改动，原有导出及许可保持不变。

```sh
# 检查一个页面是否符合设计系统
node scripts/design-lint-oklch.mjs page.html docs/design/design-system/minds.md --spacing

# 从项目的 CSS 自定义属性生成设计系统文件
node scripts/design-lint/import-design-system.mjs
```

用途：Minds 自身的 UI 实现与后续"设计模式"能力都用它做 token 守门，避免裸色值散落。

## `docs/design/craft/`

设计"工艺规则"，取自 ZCode `design-plugin` 的 `design-resources/craft/`（上游 **Open Design** 0.7.0，Apache-2.0，部分条目另有 MIT 来源）。这些是**通用设计规则**，与本项目的设计语言总纲配合使用：

| 文件                                   | 收什么                                                               |
| -------------------------------------- | -------------------------------------------------------------------- |
| `anti-ai-slop.md`                      | 七宗罪：默认靛蓝强调色、双色渐变、emoji 当图标、臆造指标、填充文案等 |
| `state-coverage.md`                    | 每个数据界面必须渲染的五种状态：加载 / 空 / 错误 / 有数据 / 边界     |
| `animation-discipline.md`              | 动效何时值得存在，时长/缓动/无障碍底线                               |
| `accessibility-baseline.md`            | WCAG 2.2 AA 工作基线，各法域合规底线                                 |
| `color.md` / `typography-hierarchy.md` | 色彩与排版层级的工艺规则                                             |
| `laws-of-ux.md`                        | UX 法则（Fitts、Hick、Miller 等）在界面中的应用                      |
| `form-validation.md`                   | 表单校验的时机、文案与错误恢复                                       |
| `rtl-and-bidi.md`                      | RTL 与双向文本                                                       |

引用的上游来源与版本见各文件头部的注释；仓库级第三方登记见根目录 `THIRD-PARTY-NOTICES.md`。

> 注意：这些文件保留原始英文与原始来源注释，**不做翻译改写**，以便与上游版本比对。Minds 自己的设计约束（Liquid Glass 分层、token 模型、主题）在 `docs/design/README.md` 中定义。
