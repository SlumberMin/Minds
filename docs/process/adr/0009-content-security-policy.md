# ADR-0009：桌面壳启用内容安全策略

- 状态：已采纳（2026-12-07）
- 影响：`apps/desktop/src-tauri/tauri.conf.json`

## 背景

`app.security.csp` 一直是 `null`，也就是没有任何 CSP。Tauri 默认允许 webview 加载任意来源的脚本。对一个界面里会渲染 runtime 输出（其中包含模型生成的 Markdown、工具输出、文件内容）的桌面应用来说，这不是"以后再说"的问题：区别在于「agent 写了奇怪的东西」和「agent 写了会执行的东西」。

## 决定

```text
default-src 'self';
script-src 'self';
style-src 'self' 'unsafe-inline';
img-src 'self' data:;
font-src 'self' data:;
worker-src 'self';
connect-src 'self' ipc: http://ipc.localhost;
object-src 'none';
base-uri 'self';
form-action 'none'
```

## 依据

- **`script-src 'self'`，不加 `unsafe-inline`**：这是这条策略的核心。入口的防 FOUC 内联脚本仍然能跑，因为 Tauri 把 CSP 作为**响应头**下发，而 `script-src 'self'` 对响应头策略下的内联脚本……**实测是生效的**（见验证表最后一行）。这一点与"浏览器里 `<meta>` 策略会挡内联脚本"的直觉不符，所以是量出来的，不是推出来的。
- **`style-src` 必须允许内联**：主题引导直接写 `documentElement.style`，文件树用内联 `paddingLeft` 表示缩进。改成外部类名会引入一堆只为满足 CSP 的类。
- **`worker-src 'self'`**：Monaco 的 language workers 由打包产物创建，不使用 `blob:`。
- **`connect-src` 含 IPC 源**：Tauri 的 `ipc:` 协议与 Windows 上的 `http://ipc.localhost`。
- **`object-src 'none'` / `base-uri 'self'` / `form-action 'none'`**：本应用不需要插件、不需要改基址、不提交表单到任何地方。

## 验证

不是"配置了就完事"，而是对着最可能被打破的部分验：

| 部分                     | 结果                                                                                               |
| ------------------------ | -------------------------------------------------------------------------------------------------- |
| 应用启动、导航与会话列表 | 正常                                                                                               |
| Monaco                   | 挂载成功，渲染 16 行                                                                               |
| 终端（xterm + PTY）      | 打开真实 shell，cwd 落在工作区根                                                                   |
| CSP 违规                 | 日志中无记录                                                                                       |
| 内联主题引导脚本         | 改 `minds.theme` 为 `dark` 后重启，`<html>` 带 `dark` 类、`color-scheme: dark`，说明脚本确实执行了 |

## 已知取舍

入口的防 FOUC 脚本仍是内联 `<script>`，在 `script-src 'self'` 下实测可执行。**不要把 `unsafe-inline` 加到 `script-src`**：一旦加上，这条策略对「runtime 输出里混进脚本」这件事就基本失效了，而后者才是它存在的理由。

若将来某次升级后主题出现闪烁，先确认内联脚本是否仍被执行（改 `minds.theme` 后重启看 `<html>` 的类），再决定是把脚本改为构建期注入的外部文件。
