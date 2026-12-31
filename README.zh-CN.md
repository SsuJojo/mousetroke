# Mousetroke（SsuJojo Fork 增强版）

[![Release](https://img.shields.io/github/v/release/SsuJojo/mousetroke?include_prereleases)](https://github.com/SsuJojo/mousetroke/releases/latest) [![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE) ![Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0098d9)

**免费开源的 Windows 全局鼠标手势软件（Rust + Tauri 2）。** 基于 [eiaao/mousetroke](https://github.com/eiaao/mousetroke)（`v0.4.17`）增强，专注无缝迁移 MouseInc 与极致日常手感：空闲常驻内存约 16 MB（工作集可回落至 1–2 MB），零遥测、无广告。

**[官网主页](https://mousetroke-site.sujo.workers.dev) · [GitHub 仓库](https://github.com/SsuJojo/mousetroke) · [Releases](https://github.com/SsuJojo/mousetroke/releases) · [English](README.md)**

![Mousetroke 演示](docs/images/mousetroke-demo.gif)

![Mousetroke 设置界面](docs/images/settings-zh.png)

## 本 Fork 专属增强

| 增强项 | 说明 |
|---|---|
| **MouseInc.json 一键导入** | 内置原生 Rust 模块（`crates/mousetroke-core/src/mouseinc.rs`）与设置界面「导入与导出」入口，完整转换手势库、应用分组、排除名单、边缘滚轮、触发角与外观设置，并修正单位格 `50` 整除截断问题。 |
| **64 点曲线 Shape 识别** | 顶点数 ≥ 5 的复杂手势（`P`、`M`、`C`、`O`、`S`、`SQUARE` 等）自动转换为 64 点归一化 `Step::Shape` 模板，画圆弧也能丝滑命中。 |
| **隐藏窗口到托盘** | 新增 `WindowOpKind::HideToTray`。托盘右键菜单动态列出已隐藏窗口，支持单项或全部恢复；退出程序时自动全部恢复，绝不丢窗口。 |
| **可选管理员静默自启** | 支持普通 `HKCU\...\Run` 与最高权限计划任务（`/SC ONLOGON /RL HIGHEST`，登录无 UAC 弹窗），带 5 秒状态缓存与 12 秒 UAC 等待上限。 |
| **0ms 即时文字反馈** | 取消 `300ms` 停留限制，支持 `hold_ms = 0` 松手瞬间消失；关闭箭头时拖动即实时显示动作名或「未识别」，并移除涂鸦超长「你小子想干嘛！」弹窗。 |
| **可见控制台 + Ping 防注入** | 启动 `cmd.exe` / `powershell.exe` / `pwsh.exe` 时走 `ShellExecute("open")` 正常弹出可见窗口；`cmd /k ping` 自动剥离 URL 协议/路径提取纯 host 并拦截 shell 元字符。 |
| **更新源指向本仓库** | `Cargo.toml`、`update.rs`、Issue 与 GitHub 链接全部指向 `SsuJojo/mousetroke`。 |

## 保留的上游核心特性

- 内置五十多个可编辑手势 + 自定义自由录制
- 程序分组（`程序 → 分组 → 全局`）、排除列表、全屏自动暂停、`Win+Esc` 全局暂停
- 屏幕边缘滚轮与触发角（音量、外接屏 DDC/CI 亮度等）
- 八种动作：按键序列、窗口操作、打开程序、打开网址、运行命令、媒体/系统键、弹出菜单、Lua 脚本
- 截图、贴图、取色、OCR（Windows / 微信）、可选圈选问大模型
- WebDAV 配置同步、11 种界面语言、便携版（`mousetroke.ini`）

## 从源码构建

Windows 上需要 Rust（stable MSVC）、Node.js 22+、Python 3：

```bat
git clone https://github.com/SsuJojo/mousetroke.git
cd mousetroke
scripts\build.cmd
cargo test -p mousetroke-core mouseinc
```

| 目录 | 说明 |
|---|---|
| `crates/mousetroke-core` | 配置 schema、识别器、`shape`、`mouseinc` 导入器、匹配器 |
| `crates/mousetroke-engine` | 捕获状态机、即时文字提示（`0ms` 支持） |
| `crates/mousetroke-win` | 低级钩子、覆盖层、`HideToTray`、管理员 `autostart`、可见控制台与 ping 校验 |
| `crates/mousetroke-settings` | Tauri 2 + React 设置界面（打开时才运行） |
| `site/` | 复刻的双语静态官网，已部署至 Cloudflare Workers（`mousetroke-site.sujo.workers.dev`） |

## 致谢与许可证

[MIT](LICENSE) — 基于 [eiaao/mousetroke](https://github.com/eiaao/mousetroke)。
