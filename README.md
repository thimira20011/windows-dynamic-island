# Windows Dynamic Island

[![CI](https://github.com/thimira20011/windows-dynamic-island/actions/workflows/ci.yml/badge.svg)](https://github.com/thimira20011/windows-dynamic-island/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/thimira20011/windows-dynamic-island?label=release)](https://github.com/thimira20011/windows-dynamic-island/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0078D4)](#installation)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-DEA584)](#architecture)
[![License: MIT](https://img.shields.io/badge/license-MIT-34d399)](LICENSE)

A lightweight, local-first, hardware-friendly **Dynamic Island desktop hub** for Windows 10 and 11 — powered by a zero-unsafe Rust core, native Win32/WinRT system integration (`windows-rs`), and a fluid top-attached liquid UI running on Windows' built-in WebView2 runtime (**~8 MB** standalone executable, zero Electron bloat).

---

## Features

### Liquid Shell & OLED Burn-In Care
- **Flush Top-Center Concave Notch (`y = 0`):** Seamless concave shoulder fillets anchored to the top display bezel using DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) + `WS_POPUP` + `DWMNCRP_DISABLED` for zero titlebar or 1px border artifacts.
- **60–240 Hz Zero-Rerender Spring Physics:** Sub-stepped damped harmonic oscillator drives SVG notch geometry directly via DOM refs during transitions and halts completely (0% CPU) at rest.
- **3 Surface Materials + Follow Windows Theme + Manual Glass Opacity (`25%–96%`):**
  - **OLED Black (`#000000`):** True pixel-off background with collapsed hairline & shadow hidden for zero subpixel wear.
  - **Liquid Glass:** Smoked translucent obsidian surface with adjustable transparency slider, subtle frosted micro-grain, and specular refraction rim.
  - **Frosted Daylight:** WCAG AA high-contrast translucent light glass tuned for bright workspaces, with optional automatic **Follow Windows Theme** switching.
- **Built-In OLED Care Mode:** `±2px` micro pixel shift orbiting compact pill contents every 60 seconds, configurable **Idle Dim** or **Stealth Whisper Collapse** (`15s / 30s / 60s`), and flicker-free **Fullscreen Auto-Hide** that also suspends background telemetry & audio-meter IPC when hidden.
- **Browser Tab Bar Protection (`Dodge | Reserve | Tuck | Off`):** Prevents the top-center pill from hiding or blocking browser tabs — **Smart Dodge** *(default)* retracts the pill into a `4px` click-through top-bezel sliver whenever your cursor approaches the tab strip (bump the top `4px` edge to open), **Reserve Top Space** uses native Windows `SHAppBarMessage` (`ABE_TOP`) so maximized windows snap cleanly below the pill, **Auto-Tuck** keeps a `4px` sliver while maximized browsers are focused, and holding `Alt` grants instant click-through in any mode.
- **Animated Companion & Real WASAPI Audio Wave:** Optional procedural blinking SVG cat mascot inside the compact pill, plus a real-time **WASAPI `IAudioMeterInformation` audio-reactive bottom wave** tinted from active album art (0% CPU when paused or hidden).

### Live Compact Pill Activities
- **Music + Album Art + Synced Lyrics:** Windows SMTC integration displaying album artwork, dominant accent color wash, source app badge, scrubbable timeline, transport controls, and cached LRCLIB synced lyrics.
- **Active Downloads:** Kernel-event watcher (`ReadDirectoryChangesW`) on `%USERPROFILE%\Downloads` showing live filename, downloaded size, and `MB/s` speed.
- **AI Coding Agent Monitor:** Watches **Claude Code** (`~/.claude/projects`) and **Codex** (`~/.codex/sessions`) transcripts and exposes a local loopback hook (`POST http://127.0.0.1:47821/agent`) for live agent steps and approval alerts.
- **Mic & Camera Privacy:** Reads Windows `ConsentStore` registry to surface active microphone/webcam indicators and app names.
- **Real-Time Network Traffic (`↓ / ↑` + Dual-Trace Oscilloscope):** Zero-allocation 64-bit kernel `GetIfTable2` per-`NET_LUID` throughput sampler showing live Download & Upload speeds in the compact pill, a live 24-second dual-trace SVG oscilloscope on the Home telemetry card, and a clickable mini sparkline dock capsule to peek CPU/RAM/Network even while media is playing.
- **VPN & Battery Status:** Detects active WireGuard / Wintun / OpenVPN / Tailscale / PPP tunnel interfaces via `GetAdaptersAddresses`, alongside live battery percentage & charge state.

### Non-Focus-Stealing Productivity Hub
- **Home Control Center:** Rich media card, live **WASAPI Master Volume** slider + mute + **Audio Output Device Switcher** (`Speakers ▾`), **Quick App Launcher Dock** with cached native Windows icons (`SHGetFileInfoW`), and one-click **Plain Text** clipboard formatting strip.
- **Clipboard History (Text + Image Screenshots, Zero-Focus-Steal Paste):** Event-driven `WM_CLIPBOARDUPDATE` listener storing SHA-256 deduplicated text and `CF_DIB` screenshot thumbnails locally in SQLite (automatically honoring password-manager exclusion markers). Clicking any text or image entry pastes directly into your active window via `SendInput(Ctrl+V)` without stealing focus.
- **Drag-and-Drop File Shelf:** Drag files onto the top bezel to auto-expand and stage them (with compact pill count badge), then drag any staged card straight back out into browsers, chat apps, or Explorer via native Windows OLE (`SHCreateDataObject` + `DoDragDrop`), or reveal in Explorer in one click.
- **Notes, Pomodoro Timer & Natural-Language Reminders:** Multi-folder notes with interactive checklists & lightweight inline formatting (`**bold**`, `*italic*`, `~~strike~~`, `==highlight==`), a circular Pomodoro countdown ring (`5m / 15m / 25m / 45m`, `+1 min`, compact pill progress ring + Web Audio chime), and an offline natural-language reminder parser (`"Call mum tomorrow at 9"`, `"Review PR in 25 min"`) with `+5m` snooze alerts.
- **Offline Text Tools:** Instant `UPPER`, `lower`, `Title`, `camelCase`, `snake_case`, `kebab-case`, whitespace clean, line sort/dedup, JSON pretty/minify, URL & Base64 codec, SHA-256 hash, and live `chars / words / lines / bytes` stats.
- **Screen Capture Suite:** Area & Full-Screen screenshots with built-in Canvas Markup Editor (Arrow, Box, Pen, Blur/Pixelate redaction, Text, Undo/Redo → Copy `CF_DIB`+`PNG`, Save, or Send to Shelf), offline **Windows OCR** (`Windows::Media::Ocr`), pure-Rust **QR Code Scanner**, **11×11 Magnified Color Picker Loupe** (HEX/RGB/HSL + SQLite swatches), and native **Screen Recorder** to hardware H.264 `.mp4` (Windows Media Foundation) or `.gif` with live `● 0:14 | MP4 | ■ Stop` pill HUD.
- **Quick Toggles, Weather, Custom Command Bar & Local BYOK AI Chat:** Native Windows Wi-Fi & Bluetooth radio toggles (`Windows::Devices::Radios`), Windows Dark/Light Mode switch, DDC/CI + WMI display brightness slider, keyless Open-Meteo Weather forecast (30-min SQLite cache), live-rebindable **Command Bar** (`Alt+Space` / `Ctrl+Space` / `Ctrl+Shift+Space` / `Alt+K` / `Off` — Start Menu app search, math/unit calculator, `/slash` commands), and streaming OpenAI-compatible **BYOK AI Chat** (**Gemini**, **OpenAI**, **OpenRouter**, **Groq**, **DeepSeek**, **Ollama**, **LM Studio**) with Windows DPAPI-encrypted API keys, **Test Connection**, Markdown/code copy blocks, and Stop streaming.
- **Built-In SHA-256 Verified GitHub Release Updater:** Checks GitHub Releases (configurable auto-check in Settings), verifies binary integrity against official `SHA256SUMS.txt` in a user-private staging directory, and applies either the NSIS/MSI installer or a pure-Rust atomic NTFS portable `.exe` self-swap (zero PowerShell scripts).
- **100% Local Data:** Settings, clipboard history, file shelf, notes, reminders, color swatches, AI threads, DPAPI-encrypted API key, pinned dock apps, weather cache, and lyrics cache live locally in SQLite (`%LOCALAPPDATA%\dev.thimira.windows-dynamic-island\island.db`).

---

## Installation

### Download Standalone Executable or Installer (Recommended)
1. Grab **`windows-dynamic-island-v1.2.0-windows-x64.exe`** (portable) or the **NSIS / MSI installer** from the [Releases page](https://github.com/thimira20011/windows-dynamic-island/releases).
2. Double-click to run — Windows 10/11 includes WebView2 out of the box.
3. Hover over the top-center pill to expand, click the pill to pin/unpin, or right-click the Windows system tray icon for quick actions.
4. Future updates show a live indicator on the **Settings** gear icon and install in one click.

### Publishing New Updates (Maintainers)
Every tag matching `v*` triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which runs the full TypeScript/Vitest/Clippy/Rust test suite, builds the portable `.exe`, NSIS `*-setup.exe`, and MSI `*.msi` installers, generates `SHA256SUMS.txt`, and publishes a GitHub Release that existing installations automatically detect:

```powershell
# 1. Bump version in Cargo.toml, src-tauri/tauri.conf.json, and ui/package.json
# 2. Commit and push a version tag:
git tag v1.0.1
git push origin v1.0.1
```

### Build From Source
**Prerequisites:** Windows 10/11, Rust `1.85+` (`x86_64-pc-windows-msvc`), Node.js `22+`.

```powershell
# 1. Install and build the frontend bundle (embedded into the Rust binary)
npm --prefix ui ci
npm --prefix ui run build

# 2. Build the optimized standalone release executable
cargo build --release -p windows-dynamic-island

# Output binary:
.\target\release\windows-dynamic-island.exe
```

---

## AI Coding Agent Hook Integration

Any local script, Claude Code hook, or Codex hook can push live status updates to the compact pill over localhost (no authentication needed; bound strictly to `127.0.0.1`):

```powershell
# Show active agent step
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:47821/agent `
  -ContentType "application/json" `
  -Body '{"agentName":"Claude Code","summary":"Running cargo test","waitingApproval":false,"finished":false}'

# Clear when finished
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:47821/agent `
  -ContentType "application/json" `
  -Body '{"agentName":"Claude Code","summary":"Done","finished":true}'
```

---

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the complete technical deep-dive (3-state Win32 focus machine, resource optimization budget, and SQLite schema).

```mermaid
flowchart LR
    UI["ui/ (React + TS + Tailwind v4)<br/>120 Hz Zero-Rerender Spring SVG"] <--> IPC["Tauri v2 Typed IPC & Events"]
    IPC <--> Host["src-tauri/ (Win32/WinRT FFI)<br/>DWM Overlay · SMTC · WASAPI · Clipboard · Dock · Watchers"]
    Host --> Core["crates/island-core (#![deny(unsafe_code)])<br/>ActivityQueue · SQLite · Lyrics · Agent Parser · Text Tools"]
```

| Directory | Responsibility |
| :--- | :--- |
| `crates/island-core` | Zero-`unsafe` pure domain logic, damped spring physics, `ActivityQueue`, LRC & agent parsers, offline text transforms, and WAL SQLite migrations. |
| `src-tauri` | Thin Windows native host: borderless DWM overlay, 3-state focus machine, SMTC media + artwork, WASAPI audio mixer, `WM_CLIPBOARDUPDATE` listener, native icon dock, and kernel-notified watchers. |
| `ui` | Self-hosted `Plus Jakarta Sans` + `JetBrains Mono` frontend bundle with OLED/Liquid Glass themes and zero-rerender spring morphing. |

---

## Roadmap

| Phase | Scope | Status |
| :---: | :--- | :--- |
| **0** | Fix Windows 11 DWM border & classic titlebar artifacts | Shipped |
| **1 & 1.5** | Tauri v2 Liquid Notch shell, OLED Care, Liquid Glass, Settings, System Tray | Shipped |
| **2** | Live Downloads, Mic/Cam Privacy, VPN, AI Coding Agents, SMTC Timeline & Synced Lyrics | Shipped |
| **3** | Home Hub: WASAPI Volume & Output Switcher, Native-Icon Quick App Dock | Shipped |
| **4** | Zero-Focus Clipboard History, Drag-and-Drop OLE File Shelf & Offline Text Tools | Shipped |
| **5** | Notes with Folders & Checklists, Pomodoro Timer, Natural-Language Reminders | Shipped |
| **6** | Area/Full Screenshots + Markup, Offline Windows OCR, QR Scanner, Color Picker, MP4/GIF Recorder | Shipped |
| **7** | Quick Toggles (Wi-Fi/BT/VPN/Dark Mode/Brightness), Weather, Command Bar (`Alt+Space`), Local BYOK AI Chat | Shipped |
| **8** | Live WASAPI audio wave, image clipboard history, custom Command Bar shortcut, resource optimizations, UI polish, in-app GitHub auto-updater & automated NSIS/MSI release pipeline | Shipped |
| **9** | **v1.1.0 Hardening & Efficiency Release:** SHA-256 pure-Rust atomic updater, DPAPI entropy & same-origin AI key protection, loopback webhook & clipboard privacy hardening, capped Tokio pool + zero-idle-SQL scheduler + mode-adaptive telemetry/WASAPI/SMTC, lazy code-split UI + WOFF2-only fonts, WCAG AA Daylight overhaul & keyboard accessibility | Shipped |
| **10** | **v1.2.0 Browser Tab Bar Protection:** Smart Dodge (`4px` click-through bezel retraction + top-edge wake), native `SHAppBarMessage` Reserve Top Space with clean exit guards, Auto-Tuck on maximized browsers, always-on `Alt` ghost click-through, and browser tab-drag File Shelf isolation | Shipped |

---

## Development & Verification

```powershell
# Frontend unit tests, TypeScript check, and Vite build
npm --prefix ui run test
npm --prefix ui run build

# Rust formatting, strict Clippy, and workspace unit tests
cargo fmt --all -- --check
$env:CARGO_BUILD_WARNINGS = "deny"; cargo clippy --workspace --all-targets
cargo test --workspace
```

## License

Licensed under the [MIT License](LICENSE).
