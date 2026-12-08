# ADR-0011: 原生 Liquid Glass 表面（Windows）

- 状态：提议（代码已接入，真机验证待做）
- 日期：2026-12-08
- 决策者：main

## 背景

参考图（QuotaView 的深色玻璃 × 紫色环境光）要求的不是磨砂玻璃，而是**真玻璃**：背景透出来、边缘折射、有镜面高光、克制的色散。CSS `backdrop-filter` 做不到——它只模糊**应用内部**的背景；Windows Mica 只给壁纸色调，没有折射与高光。

`docs/design/liquid-glass.md` §5 的调研结论指向 [alphamerics/liquid-glass](https://github.com/alphamerics/liquid-glass)（MIT）：Windows Graphics Capture + D3D11 + HLSL，真折射、双 Kawase 模糊、色散，broker 会话单例解决捕获开销。

## 决策

1. **接入上游 crate，用 git 依赖锁定 commit**（`rev = 50ee08e5…`），不 vendor 13 200 行源码。理由：crate 是 Windows-only 且仍在活跃迭代，锁 commit 已足够复现；vendor 反而要承担 13 k 行的同步成本。
2. **依赖必须是 `cfg(windows)` 条件依赖**。上游 crate 直接构建在 Win32/D3D11 上，在 macOS/Linux 上根本无法编译，而项目要三平台发布。CSS 玻璃在其它平台是既定降级路径。
3. **默认关闭，靠 `MINDS_NATIVE_GLASS` 环境变量开启**。原生路径仍在真机验证阶段（多显示器、DPI 缩放、窗口移动、HDR），不能让未验证的路径影响默认体验。
4. **broker 用我们自己的 trampoline 二进制**（`crates/glass-broker`），与 app 用同一个 commit 的 crate，协议版本必然一致。上游 crate 会自动 spawn 同目录下的 broker。
5. **失败必须静默降级**：surface 创建失败时记录日志，CSS 玻璃继续工作，不弹窗、不阻塞启动。

## 已知约束（来自上游文档）

- 窗口必须是**透明、无边框 overlay**：`transparent: true`、`decorations: false`、`backgroundColor: "#00000000"`、`shadow: false`；
- 必须在 `additionalBrowserArgs` 强制 `--force-device-scale-factor=1`（矩形按物理像素推送，DPI 缩放的 DOM 会错位）；
- 必须用 `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` 把 web UI 排除在自身捕获之外，并设置 `WS_EX_LAYERED`。

## 后果

- **正面**：玻璃从"CSS 近似"升级为真材质，参考图的关键特征（透射、折射、高光、色散）终于有实现路径。
- **代价**：Windows 专属代码路径；打包需要带上 broker 可执行文件；三平台 CI 需要 cfg 隔离验证。
- **风险**：`GlassSurface` 只实现了 `Send` 而非 `Sync`，不能直接交给 Tauri 的状态管理——用 `Mutex` 包装解决（crate 内部已经用 `unsafe impl Send`）。

## 待验证（下一步）

- 真机启动（`MINDS_NATIVE_GLASS=1`）后的视觉对照：透明度、边缘高光、色散是否达到参考图水平；
- 多显示器 / 混合 DPI 下的 `sync_bounds` 正确性；
- 窗口移动与缩放时的表面跟随；
- broker 在打包产物中的分发方式（`externalBin` 或 resources）。
