# dsh-pilot：桌面操作插件分析

> 对象：<https://github.com/momasiku/dsh-pilot> · `@momasiku/dsh-pilot` 0.7.7 · MIT · 克隆基线见 `.research/dsh-pilot`（2026-12-07）
>
> 证据等级：**【本机】** = 直接读源码（`lib/index.js` 2023 行、PowerShell 脚本 1075 行）与 README；【推断】= 基于实现的语义推断。
> 只读分析；未在 Windows 上实际运行该插件。

## 1. 它是什么

**给 DSH 加"眼睛和手"**：模型看真实屏幕像素、驱动真实鼠标键盘，任务包括 CAD、WPS、浏览器、微信。

| 项   | 事实                                                                                       |
| ---- | ------------------------------------------------------------------------------------------ |
| 形态 | DSH 插件（peer 依赖 `@deepseek-ai/dsh-tools` 等），通过 `cordis.patch.yml` 自带 loader row |
| 实现 | Node 插件层（`lib/index.js`）+ **常驻 PowerShell worker** + WPF overlay                    |
| 平台 | 仅 Windows；要求 PowerShell 5.1 或 7；模型需支持图像                                       |
| 工具 | `screen_view`、`desktop_control`、`desktop_sequence`（三个）                               |
| 热度 | 230 stars / 16 forks / 66 commits / 0.7.7                                                  |

规模：`lib/index.js` 2023 行、`_dsh-overlay.ps1` 651、`_dsh-action.ps1` 628、`_dsh-capture.ps1` 320、`_dsh-win32.ps1` 279、`_dsh-uia.ps1` 168，加 9 个 smoke 脚本。

## 2. 最值得学的：把"点得准"拆成三个可堵的漏洞【本机 README + 源码】

视觉驱动点击最常见的失败是"坐标差一点点"。它把来源拆成三个并逐个堵上：

### 2.1 两端都声明 per-monitor DPI 感知

`_dsh-win32.ps1:50` 的三级降级：

```powershell
public static bool BecomeDpiAware() {
    try { if (SetProcessDpiAwarenessContext(new IntPtr(-4))) return true; } catch {}  // PER_MONITOR_AWARE_V2
    try { if (SetProcessDpiAwareness(2) == 0) return true; } catch {}
    try { if (SetProcessDPIAware()) return true; } catch {}
}
```

README 给的反例很有说服力：非 DPI 感知进程会把 2560×1600 的屏幕看成 1707×1067，按这种截图算出的点击**必然偏**。传感器（截图）与执行器（注入）**在做任何事之前**都先声明，所以一个图像像素 = 一个物理屏幕像素。

> 对 Minds：Tauri/WebView 与 Rust 侧都要考虑 DPI。若 Minds 做桌面控制，**执行侧必须是 DPI 感知进程**，且与截图侧一致。

### 2.2 每张图带坐标刻度尺

上沿与左沿每 200px 一个刻度，标注的是**屏幕坐标**（不是图像偏移）。关键洞察：**刻度是屏幕坐标，所以图片被压缩后刻度依然有效**。

### 2.3 交付尺寸契约是条件式的

这是最精彩的一处。注释直说了问题：

> The store hands back a normalized image, and then the request pipeline shrinks it again to fit the model's image budget — **after this plugin has let go of it**, which is why a frame that really was 1:1 at capture can still reach the model smaller.

也就是说：插件把图交给宿主后，宿主还可能再缩一次。所以它**预测** pipeline 的缩放（`projectedRequestSize`，镜像宿主 `requestImageDimensions()`），并在图片真的被缩小时输出：

```text
<delivered_scale>delivered 1974x873 = 0.873x capture; multiply image readings by 1.1454 to get screen pixels</delivered_scale>
```

且只有在"交付尺寸 == 采集尺寸"时才承诺"照用 x、y 即可"。

> 对 Minds：这是**"跨层契约"的教科书案例**。任何经过多道处理（采集 → 传输 → 再压缩）的视觉数据，坐标系都会漂移；正确做法不是假设 1:1，而是**把实际比例显式告知消费方**。

### 2.4 帧去重

每次截图带 `frameHash`，与同会话上一帧逐字节相同就不重复附图、不重复存储，结果写 `unchanged: true`，并明确告诉模型"你手上那张图的坐标继续有效"。

> 这既省 token 也省"模型重新猜坐标"的漂移。

## 3. 性能：常驻 worker 而不是一次性脚本【本机】

`desktop-worker.ps1` 顶部注释给了实测数字：

> every action and every frame used to cost a process start plus an `Add-Type` compile of the C# bridge, which measured **~0.9 s each**. Here the bridge is compiled once and the process stays alive.

| 请求                         | 一次性脚本 | 常驻 worker |
| ---------------------------- | ---------- | ----------- |
| 动作                         | ~0.9–2.0 s | **6–12 ms** |
| 截图（主屏，2560×1600@150%） | ~1.2–2.3 s | **~0.5 s**  |

协议设计：**一行一个请求、一行一个响应，UTF-8 JSON，base64 包裹**（避免 PowerShell 管道编码问题）。启动先写 `{ ok: true, ready: true, pid }`。

有个细节值得抄：`[Console]::In` 按机器 locale（936/GBK）解码，UTF-8 BOM 会变成两个乱码字符导致 base64 失败；所以它显式用 `StreamReader(..., UTF8Encoding($false), true)` 读。

> 这是"Windows 上跨进程文本协议的编码坑"的实战解法。

## 4. 安全性：七条可枚举的规则【本机 README + `sequenceRisk`】

`lib/index.js:1384` 的 `sequenceRisk()`：

```js
const RISK_ORDER = { low: 0, medium: 1, high: 2 };
// 批次级别声明 + 每个 step 的 risk 取最大值
if (RISK_ORDER[effective] > 0 && confirm !== true) {
	throw new Error("desktop_sequence refused before touching the desktop: ...");
}
```

README 列的七条：

| #   | 规则                          | 实现要点                                                                                    |
| --- | ----------------------------- | ------------------------------------------------------------------------------------------- |
| 1   | **风险先声明、后强制**        | medium/high 批次或含 high 步骤，**碰桌面之前**就拒绝，除非 `confirm: true`                  |
| 2   | `dryRun: true` 只校验并列计划 | 不执行                                                                                      |
| 3   | **默认遇错即停**              | `focus` 失败不会有"接着往面前窗口打字"的后续                                                |
| 4   | **定向输入**                  | 指定 `hwnd` 时，注入前再次置前，点击不落进旁边窗口                                          |
| 5   | **结果不明绝不静默重试**      | worker 在请求送达后死掉 → 按失败上报而不是重放（可能已生效）；截图无副作用才重试            |
| 6   | **中断是真的能中断**          | Esc 写取消令牌，动作循环逐步轮询（拖拽中、等待中、截图前都查），拖拽在 `finally` 里松开按键 |
| 7   | **不假装成功**                | 无法向提权窗口注入就如实报错                                                                |

> 第 5 条特别值得记住：**"可能已生效"的非幂等操作不能重试**。这与 OMP 的审批 fail-closed、Codex 的 `acceptWithExecpolicyAmendment` 是同一种思维。

第 6 条的 `abortableWait` 也有洞察：

> A plain timer would sit through a 900 ms settle after the takeover was already called off, which is the one moment the ring most obviously lies.

即中止后还傻等 settle，用户会看到"圆环还在转"——**取消必须穿透所有等待点**。

## 5. 控件树：UIA 比截图更准【本机】

`_dsh-uia.ps1` 开篇就说明了为什么存在：

> screen_view returns pixels. Finding a control in pixels costs the model a guess at coordinates plus another frame to confirm the guess. UI Automation hands over the control's role, name and bounding rectangle directly, so a click becomes 'the centre of this rect' instead of 'where I think that button is'.

实现上的实测结论：

| 方式                               | 674 节点窗口耗时                    |
| ---------------------------------- | ----------------------------------- |
| `TreeWalker`（忽略 cache request） | ~2.7 s（每节点 6–7 次跨进程读）     |
| **`FindAll` + `CacheRequest`**     | **~270 ms**（一次调用填满所有属性） |

代价：扁平列表没有父子结构，节点用**列表内位置**寻址；且**不跨调用缓存**——"索引只对产出它的那次列举有意义，重读是唯一能发现变化的方式"。

> 这是很成熟的取舍：**用可预测的性能换结构信息，并用"索引会失效"的显式语义避免悬空引用**。

## 6. 视觉反馈：overlay 是画出来的，不是接管指针【本机】

`_dsh-overlay.ps1` 的设计说明：

> The halo is DRAWING, not the pointer itself: this process never calls `SetCursorPos` and never installs an input hook, because either would add exactly the input lag that makes a person's own mouse feel broken while an agent drives. Windows draws the real cursor above every window, so the ring and glow sit under it and the pointer reads as larger and lit without being replaced.

两个可迁移的原则：

1. **状态展示不能干扰用户操作**：不挂钩子、不动光标，只画视觉层。
2. **防止重复实例在付出代价之前完成**：用命名 Mutex 先判重，再做 C# 编译与 WPF 加载（后者 1.5–3 s），否则"两个 overlay 同时轮询"会持续数秒。

## 7. 工程治理：兼容性 CI 与 semver 陷阱【本机】

`.github/workflows/compat.yml` 的注释点出了问题的本质：

> This plugin runs **inside the host process**, so a change to the harness API is a change to this plugin's runtime.

所以它有**每日定时 CI**，装 registry 上当天的 `@next`，跑 `check-peers` + `smoke` + `render-smoke`。它刻意排除需要交互桌面的测试，那些留作本地检查。

`tools/check-peers.mjs` 揭示了一个极隐蔽的坑：

> 两个评估器读同一份 peer 声明：
> - dsh 自己的 gate：`satisfies(version, range, { includePrerelease: true })`
> - pnpm / npm：`satisfies(version, range)`（默认规则）
>
> 它们对 prerelease 范围的判定不同，**一个范围能过 gate 却装不上**。`>=0.1.5-rc.2 <0.3.0-0` 在 gate 下匹配 `0.2.0-rc.2`，但在 pnpm 下不匹配 —— 因为 node-semver 只有在范围内某个 comparator 位于同一 `major.minor.patch` 且带 prerelease 标签时才允许 prerelease 命中。
>
> 解法：把每一代拆成独立的 `||` 分支：
> `">=0.1.5-rc.2 <0.2.0 || >=0.2.0-rc.1 <0.3.0-0"`

> 对 Minds：只要我们做"插件跑在宿主进程内"，就必须有**每日对 `@next` 的加载冒烟**与**双评估器的 peer 校验**。这条几乎可以直接照抄思路。

## 8. 交付表达：结果信封与错误信息【本机】

`index.js:890` 起构造的 `<screen_capture>` 信封：

```xml
<screen_capture>
<kind>window</kind>
<image_size delivered="1974x873" captured="2560x1600">1974x873</image_size>
<physical_origin>0,0</physical_origin>
<scale>1.5</scale>
<screens>...</screens>
<cursor>...</cursor>
<foreground_window>"..." (process, class ...) at bounds</foreground_window>
<file>.dsh-pilot/...</file>
<delivered_scale>...</delivered_scale>
</screen_capture>
```

以及错误信息的写法（这是最值得抄的部分之一）：

```
desktop_sequence refused before touching the desktop: this batch is declared medium risk (#3 key (ctrl+s)). 
Show the user what it will do, then re-issue the same steps with confirm: true — or run the risky step 
on its own so it can be reviewed alone.
```

它不只是说"失败"，而是**告诉模型下一步该怎么做**（展示给用户 → 重新提交带 confirm → 或单独执行以隔离风险）。

`tolerant` 的报错也是：

```
could not bring X to the foreground; 'holder' still holds it, so the rest of this batch would land there. 
Pass tolerant: true on this step if the coordinates are right either way.
```

> 这印证了 [07](../07-mechanisms-to-adopt.md) 里的一个原则：**工具的错误信息是给模型看的提示词**，要包含"为什么"和"怎么改"。

## 9. 对 Minds 的启示

| #   | 机制                                                          | 落点                                         | 优先级 |
| --- | ------------------------------------------------------------- | -------------------------------------------- | ------ |
| 1   | 执行侧与截图侧都声明 per-monitor DPI 感知                     | 若做桌面控制（Phase 5），`crates` 侧必须一致 | P2     |
| 2   | 交付尺寸契约：比例显式化，不假设 1:1                          | 任何多道处理的视觉数据（截图、设计预览）     | P1     |
| 3   | 坐标刻度尺（屏幕坐标而非图像偏移）                            | 桌面控制的截图产物                           | P2     |
| 4   | `frameHash` 帧去重 + "坐标继续有效"语义                       | 视觉类工具的 token 优化                      | P2     |
| 5   | 常驻 worker 替代一次性进程（0.9 s → 6–12 ms）                 | `crates/runtime` 的 PTY/执行宿主；工具宿主   | P1     |
| 6   | 跨进程文本协议用"一行一 JSON + base64"并显式 UTF-8 读         | Windows 上的 Rust↔子进程通信                 | P1     |
| 7   | 风险先声明后强制 + `dryRun` + 遇错即停 + 不静默重试非幂等操作 | 桌面/浏览器控制的审批模型                    | P2     |
| 8   | 取消令牌逐步轮询，拖拽在 `finally` 释放                       | 长动作的可中断性                             | P2     |
| 9   | 优先 UIA 控件树（FindAll + CacheRequest），索引不跨调用       | 桌面控制                                     | P2     |
| 10  | overlay 只画不接管；先判重再付编译代价                        | 状态展示与多实例防重                         | P2     |
| 11  | 插件跑在宿主内 → 每日对 `@next` 的加载冒烟                    | 插件体系 CI（Phase 4）                       | P1     |
| 12  | peer 范围要同时过 gate 与 npm/pnpm（prerelease 陷阱）         | 插件发布（Phase 4）                          | P1     |
| 13  | 错误信息包含"为什么 + 怎么改"                                 | 所有工具返回                                 | P0     |

## 10. 局限与边界

- **仅 Windows**（Win32 + PowerShell + UIA + WPF overlay），无跨平台抽象。
- 依赖 PowerShell 的启动成本，用常驻 worker 规避而非消除。
- 依赖模型支持图像；无 OCR 兜底。
- 注释里也承认：UIA 扁平列表丢失层级，索引会失效。
- 与 DSH 进程内耦合，所以需要每日兼容性 CI 来对冲。

## 11. 一句话总结

这个插件最值得学**不是"怎么点鼠标"，而是它把每一个不可靠的环节都变成了显式契约**：DPI 一致、交付比例、帧哈希、风险等级、取消令牌、错误下一步。这些正是 Minds 做"桌面/浏览器操作"时最容易忽略的部分。
