# Minds 快速上手

## 安装

1. 从 [Releases](https://github.com/SlumberMin/Minds/releases) 下载对应平台的安装包（Windows：`.msi` 或 `-setup.exe`）。
2. 安装包暂未签名：Windows 出现「已保护你的电脑」时点「更多信息 → 仍要运行」。

## 第一次打开

1. **新手教程**：四页，介绍 Minds 和一条任务的完整路径，可跳过。
2. **AI 引擎**：自动检测本机 OMP；没有就点「自动下载」，按 SHA-256 校验，不覆盖你自己装的版本。版本不匹配时可下载匹配版本。
3. **模型服务商**：在终端运行 `omp setup` 登录或填 API key。向导会显示检测到的模型数量；为 0 时对话会失败。
4. **操作权限**：默认「写操作需审批」。

## 一条任务

打开项目 → 写下目标并发送 → AI 要写文件时审批（批准前自动快照）→ 回合结束看改动卡：查看 Diff / 运行检查 / 历史与恢复。

常用快捷键：`Ctrl+K` 命令面板，`Ctrl+N` 新建任务，`Ctrl+1/2/3/4` 切换工作台 / 工作区文件 / 追踪 / 工具，`Ctrl+,` 打开设置。

## 出问题时

- 「没有可用的模型」：运行 `omp setup` 后在向导里点「重新检查模型」。
- 原生玻璃异常：设置环境变量 `MINDS_NATIVE_GLASS=0` 退回 CSS 玻璃。
- 诊断包：设置 → 诊断 → 导出（不含密钥）。

## 自己打包（Windows）

```sh
bun install
bun run package:win
```

安装包在 `target/release/bundle/`（当前版本 v0.1.0），会带上原生玻璃所需的 `glass-broker.exe`。
