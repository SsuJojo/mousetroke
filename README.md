# Mousetroke (SsuJojo Fork)

[![Release](https://img.shields.io/github/v/release/SsuJojo/mousetroke?include_prereleases)](https://github.com/SsuJojo/mousetroke/releases/latest) [![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE) ![Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0098d9)

**Free, open-source global mouse gestures for Windows (Rust + Tauri 2).** Based on [eiaao/mousetroke](https://github.com/eiaao/mousetroke) (`v0.4.17`), enhanced for seamless MouseInc migration and instant daily ergonomics. Uses ~16 MB RAM (trims to 1–2 MB when idle) with zero telemetry.

**[Website](https://mousetroke-site.sujo.workers.dev) · [GitHub](https://github.com/SsuJojo/mousetroke) · [Releases](https://github.com/SsuJojo/mousetroke/releases) · [简体中文](README.zh-CN.md)**

![Mousetroke demo](docs/images/mousetroke-demo.gif)

![Mousetroke settings](docs/images/settings-en.png)

## Fork Enhancements

| Feature | Details |
|---|---|
| **MouseInc.json Importer** | Native Rust module (`crates/mousetroke-core/src/mouseinc.rs`) + Settings UI entry under *Import & Export*. Converts gestures, app groups, excludes, wheel edges, hot corners, and appearance settings, normalizing coordinates to unit-grid `50`. |
| **64-point Shape Curves** | Complex MouseInc gestures with ≥ 5 vertices (`P`, `M`, `C`, `O`, `S`, `SQUARE`, etc.) automatically convert to normalized `Step::Shape` templates so rounded arcs match naturally. |
| **Hide Window to Tray** | Adds `WindowOpKind::HideToTray`. Hidden windows appear in the tray menu for per-window or *Restore All* recovery, and are automatically restored on exit. |
| **Optional Admin Autostart** | Standard `HKCU\...\Run` key or elevated scheduled task (`/SC ONLOGON /RL HIGHEST`, no UAC prompt at logon) with a 5-second query cache and 12-second UAC wait timeout. |
| **0ms Instant Labels** | Removes the `300ms` lower bound so `hold_ms = 0` clears immediately on release; shows live action names (or *Unrecognized*) without arrow clutter when `arrows = false`. Removes the scribble easter-egg popup when `scribble_bomb = false`. |
| **Visible Console & Ping Guard** | Launches `cmd.exe` / `powershell.exe` / `pwsh.exe` visibly via `ShellExecute("open")`, and strips/validates hostnames for `cmd /k ping` to block shell metacharacters. |
| **Fork Self-Update URLs** | Repository, issue, and update endpoints point to `SsuJojo/mousetroke`. |

## Core Features (from Upstream)

- ~50 built-in editable gestures + record custom shapes
- App groups (`app → group → all`), per-app rules, fullscreen auto-pause, `Win+Esc` global pause
- Screen corners & edge scrolling (volume, brightness via DDC/CI)
- 8 action types: key sequences, window ops, launch app, open URL, shell command, media/system keys, popup menu, Lua scripts
- Screenshots, color picker, pin to screen, OCR (Windows / WeChat), optional LLM circle-to-ask
- WebDAV config sync, 11 interface languages, portable edition (`mousetroke.ini`)

## Build from Source

Requires Rust (stable MSVC), Node.js 22+, and Python 3 on Windows:

```bat
git clone https://github.com/SsuJojo/mousetroke.git
cd mousetroke
scripts\build.cmd
cargo test -p mousetroke-core mouseinc
```

| Path | Description |
|---|---|
| `crates/mousetroke-core` | Platform-independent config schema, recognizer, `shape`, `mouseinc` importer, matcher |
| `crates/mousetroke-engine` | Capture state machine, live label timing (`0ms` support) |
| `crates/mousetroke-win` | Low-level hooks, overlay, `HideToTray`, admin `autostart`, visible console & ping guard |
| `crates/mousetroke-settings` | Tauri 2 + React settings window (runs only while open) |
| `site/` | Static bilingual site deployed to Cloudflare Workers (`mousetroke-site.sujo.workers.dev`) |

## Credits & License

MIT License — based on [eiaao/mousetroke](https://github.com/eiaao/mousetroke).
