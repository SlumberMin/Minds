# ADR-0011: 原生 Liquid Glass 表面（Windows）

- 状态：**已接受**（2026-12-08 真机验证通过；分发与多屏验收待做）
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

## 真机验证的补充结论（2026-12-08）

上游文档之外，有四条是实测才发现的，都会让"玻璃没出现"变成一个查不到根因的问题：

1. **surface 必须在窗口所属线程创建**。上游用 `SetWindowPos(SWP_ASYNCWINDOWPOS)` 把玻璃面压到宿主下方，这个请求投递到**窗口所属线程**的消息队列；在异步命令的工作线程上创建，那个队列没人泵消息，堆叠从未发生，玻璃就一直压着面板（`SetWindowSubclass` 同理失败）。我们改到 `run_on_main_thread` 里创建。
2. **`WDA_EXCLUDEFROMCAPTURE` 让宿主从所有屏幕捕获里消失**。默认行为正确（玻璃采样显示器，宿主不能被自己采进去），但截图验证必须开 `MINDS_GLASS_CAPTURABLE=1`，否则看到的是"没被拍到"。
3. **两个窗口的 `additionalBrowserArgs` 必须逐字节相同**。WebView2 给参数不同的 webview 分配不同的浏览器环境，而 Tauri 的自定义协议处理器按环境注册；第二个环境没有处理器，浮窗加载出来是一张空白页。
4. **推 shader 参数要用 `set_shader_params_keeping_corner`**。整块覆盖会把归一化圆角 `capsule_radius` 打回默认的 0.5，玻璃因此画成一颗横切面板圆角的大椭圆。

另有一条与上游无关但同源的构建约束：`cargo build --release` 不带 `--features custom-protocol` 时，Tauri 编译成 dev 模式，窗口去连 `localhost:5173`，渲染进程一片空白。手工构建必须带上该 feature。

## 后果

- **正面**：玻璃从"CSS 近似"升级为真材质，参考图的关键特征（透射、折射、高光、色散）终于有实现路径。
- **代价**：Windows 专属代码路径；打包需要带上 broker 可执行文件；三平台 CI 需要 cfg 隔离验证。
- **风险**：`GlassSurface` 只实现了 `Send` 而非 `Sync`，不能直接交给 Tauri 的状态管理——用 `Mutex` 包装解决（crate 内部已经用 `unsafe impl Send`）。

## 待验证（下一步）

- 多显示器 / 混合 DPI / HDR 下的表现（当前机器只有一块点亮的屏）；
- 窗口移动与缩放时的表面跟随（`sync_bounds` 链路）；
- broker 在打包产物中的分发方式（`externalBin` 或 resources）。
