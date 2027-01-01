<div align="center">

# Windows Dynamic Island

### A native, zero-Electron **Dynamic Island desktop hub** for Windows 10 & 11

*Fluid 60–240 Hz liquid spring physics · Zero focus theft · Smart browser tab protection · True OLED care · Built in Rust + Tauri v2 (~8 MB)*

[![Website](https://img.shields.io/badge/website-live-e85d75?style=flat-square)](https://thimira20011.github.io/windows-dynamic-island/)
[![CI](https://img.shields.io/github/actions/workflow/status/thimira20011/windows-dynamic-island/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/thimira20011/windows-dynamic-island/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/thimira20011/windows-dynamic-island?style=flat-square&label=release&color=10b981)](https://github.com/thimira20011/windows-dynamic-island/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square&logo=windows)](https://github.com/thimira20011/windows-dynamic-island/releases/latest)
[![Binary Size](https://img.shields.io/badge/binary-~8.2%20MB-6366f1?style=flat-square)](#installation)
[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-ea580c?style=flat-square&logo=rust)](#architecture)
[![License: MIT](https://img.shields.io/badge/license-MIT-34d399?style=flat-square)](LICENSE)

[**Download Website**](https://thimira20011.github.io/windows-dynamic-island/) · [**GitHub Releases**](https://github.com/thimira20011/windows-dynamic-island/releases/latest) · [**Screenshots**](#screenshots) · [**Features**](#features) · [**Gestures & Shortcuts**](#gestures--shortcuts) · [**Architecture**](#architecture)

<br />

<img src="docs/screenshots/hero-home-dark.png" alt="Windows Dynamic Island — Liquid Glass Dark Home Hub with Wavy Media Progress, Volume & Mic Mute, Network Sparkline, and Audio-Reactive Contour" width="100%" />

</div>

---

## Screenshots

<p align="center">
  <img src="docs/screenshots/compact-pills.png" alt="Compact Pill Modes — Now Playing with WASAPI Equalizer, Hardware Volume HUD, Live Network & Mic-Mute Telemetry, and OLED Burn-In Care Dim & Stealth Sliver" width="100%" />
</p>

<p align="center">
  <img src="docs/screenshots/daylight-notes-timer.png" alt="Frosted Daylight WCAG AA Theme — Notes with Folders, Pomodoro Countdown Ring, and Natural-Language Reminders" width="100%" />
</p>

---

## Why Windows Dynamic Island?

Most desktop overlays either burn 300 MB of RAM on Electron, steal focus from your editor when clicked, or block your browser tabs. **Windows Dynamic Island** is engineered from the ground up with native Win32/WinRT APIs (`windows-rs`), a `#![deny(unsafe_code)]` Rust domain core, and Windows' built-in WebView2 runtime:

| | Pillar | How It Works |
| :---: | :--- | :--- |
| **8 MB** | **Ultra-Lean Native Footprint** | Standalone Rust binary, single-renderer WebView2 (`48 MB` V8 cap, `1 MB` cache cap) with `Low` memory target after 6s collapsed + debounced working-set trimming across BOTH the Rust host and WebView2 child process tree + `TrySuspend` when fullscreen/locked, `512 KB` SQLite cache with disabled `mmap` and idle `shrink_memory`, lazy & evictable Start Menu index, downscaled `160px` album art, and kernel-event watchers (0% idle CPU). |
| **0 ms** | **Zero Focus Theft** | Custom 3-state Win32 `WS_EX_NOACTIVATE` / `WS_EX_TRANSPARENT` focus machine lets you adjust volume, paste clipboard items, or drag files without ever unfocusing your game, browser, or IDE. |
| **4 Modes** | **Browser Tab Bar Protection** | **Smart Dodge** retracts the pill into a `4px` click-through bezel sliver as your mouse approaches tabs, **Reserve** docks maximized windows cleanly below the pill (`SHAppBarMessage`), **Tuck** auto-slims on browsers, and **Hold `Alt`** gives instant click-through anytime. |
| **100%** | **Local-First & Private** | No accounts, no telemetry, no cloud lock-in. Settings, clipboard history, notes, reminders, lyrics cache, and DPAPI-encrypted BYOK AI keys stay strictly on your machine in SQLite. |

---

## Features

### Liquid Shell, Shapes, Surfaces & OLED Burn-In Care
- **5 Selectable Dynamic Island Shapes + Position Anchor:** Switch live in Settings between **Notch** (concave top-bezel shoulders), **Floating** (detached iPhone-style capsule), **Capsule** (clean flush vertical drop), **Chamfer** (45° beveled HUD), and **Squircle** (continuous superellipse) — rendered with pure zero-overhead SVG math and anchorable to **Left**, **Center**, or **Right** on any monitor (with anchor-aware Smart Dodge & top-bezel wake).
- **Custom Accent Color + Auto Album Sync:** Keep **Auto** to tint the island live from playing cover art, or lock any preset jewel swatch or custom `#RRGGBB` accent color.
- **DirectComposition Borderless Shell (`y = 0`):** `WS_EX_NOREDIRECTIONBITMAP` + `WS_POPUP` + `DWMNCRP_DISABLED` eliminates every Windows 11 titlebar and 1px border artifact.
- **60–240 Hz Zero-Rerender Spring Physics:** Damped harmonic oscillator mutates SVG silhouette geometry directly on DOM refs during transitions and halts completely (0% CPU) at rest.
- **3 Surface Materials + Follow Windows Theme:**
  - **OLED Black (`#000000`):** True pixel-off shell with collapsed shadow & rim suppressed for zero subpixel wear.
  - **Liquid Glass:** Smoked obsidian translucency with manual glass opacity (`25%–96%`), frosted micro-grain, and specular rim.
  - **Frosted Daylight:** WCAG AA high-contrast light glass with optional automatic **Follow Windows Theme** switching.
- **Hardware OLED Care:** `±2px` micro pixel-shift orbit every 60s, configurable **Idle Dim** or **Stealth Whisper Collapse** (`15s / 30s / 60s`), and flicker-free **Fullscreen Auto-Hide** that ignores desktop/shell false positives.
- **Customizable Formats, Multi-Monitor Follow & Companion:** Toggle **24h / 12h** clock, **°C / °F** weather units, scale (`85%–115%`), **Follow Active Display** (450 ms hysteresis across multi-monitor setups) or locked target monitor, and optional procedural blinking **Cat** companion.

### Live Media, Audio HUD & Real-Time Activities
- **YouTube-Music-Style Wavy Media Player + Synced Lyrics:** Native Windows SMTC integration with album art, dominant-color ambient wash, animated wavy visual progress bar (flattens calmly when paused), real WASAPI peak-driven equalizer bars + album-tinted bottom liquid wave, smooth title/lyric marquee, and SQLite-cached LRCLIB synced lyrics.
- **Hardware Volume HUD, 1-Click Audio Output Cycle, Per-App Mixer & Compact Pill Ergonomics:** Pressing hardware Volume/Mute keys (via zero-polling WASAPI `IAudioEndpointVolumeCallback`) or **scrolling your mouse wheel directly over the compact pill** morphs the notch into a live volume HUD, **middle-clicking the compact pill** toggles Play/Pause without expanding, and **right-clicking the compact pill** opens an instant Quick Action bar (Awake / Audio / Mic / Pin / Settings). Cycle between **Speakers ↔ Headphones** via `Alt+Shift+A`, `/audio`, System Tray, or Home tile, and open the **Per-App WASAPI Mixer** right from the Home audio bar.
- **Instant `<50 ms` Charger, Battery & USB Drive Micro-HUDs:** Event-driven `WM_POWERBROADCAST` + `WM_DEVICECHANGE` hooks on the existing zero-CPU Win32 listener window trigger instant AC plug-in (`Charging · 86%`), unplug (`On Battery · 86% · 3h 20m`), low-battery (`≤ 20%`), full-charge (`100%`), and USB drive connect/remove (`USB Connected · E:`) micro-HUD alerts, alongside native Windows PnP Bluetooth battery badges, Caps Lock & Input Language (`EN-US`, `SI-LK`) HUDs, Mic Mute, and `RegNotifyChangeKeyValue` mic/camera privacy alerts.
- **Calendar Meeting Countdown Pill (Optional `.ics` Feed):** Paste any read-only `https://` Google Calendar / Outlook `.ics` URL in Settings (0 network calls & 0 RAM when blank) to surface upcoming/in-progress meetings (`"Standup · in 5m · Join"`) with 1-click Google Meet / Zoom / Teams join buttons right in the compact pill.
- **Adaptive Idle Battery Saver & Real-Time Network Traffic (`↓ / ↑` + Dual-Trace Oscilloscope):** Mode-adaptive telemetry automatically skips CPU/RAM/`GetIfTable2` kernel queries whenever collapsed or sleeping on laptops, while showing zero-allocation 64-bit `GetIfTable2` throughput in the pill and a live 24-second dual-trace SVG oscilloscope on Home.
- **Active Downloads, VPN & AI Coding Agent Monitor:** Kernel-event `ReadDirectoryChangesW` Downloads progress tracker (`MB/s`), VPN tunnel detection (WireGuard / Tailscale / OpenVPN / Wintun / PPP), and live **Claude Code** / **Codex** transcript + loopback webhook (`127.0.0.1:47821/agent`) monitoring.

### Complete Non-Focus-Stealing Productivity Hub
- **Customizable Home Control Center & Drag-to-Reorder App Dock:** Personalize all 8 tiles in the 2×4 Home grid from 16 built-in actions (right-click any tile or tap the pencil icon to swap in `Keep Awake`, `Switch Audio`, `Mic Mute`, `Lock PC`, `Sleep`, `Dark Mode`, `Stopwatch`, or `Settings`), drag pinned app icons left/right in the native-icon dock (`SHGetFileInfoW`), control WASAPI Volume / Per-App Mixer / Audio Output Devices, and strip rich clipboard formatting in 1 click.
- **Text & Image Clipboard History with Full-Size Preview & Auto-Expire:** Event-driven `WM_CLIPBOARDUPDATE` listener storing SHA-256 deduplicated text and `CF_DIB` screenshots locally (honoring password-manager exclusion markers). Click any entry to paste directly into your active window via `SendInput(Ctrl+V)` without stealing focus, click the eye icon on screenshots for a lazy binary-streamed full-resolution preview (*Paste / Save PNG / Send to Shelf*), and set optional auto-expire (`Off / 1h / 24h / 7d`) for unpinned items.
- **Drag-and-Drop File Shelf:** Drag files from Explorer onto the top bezel to stage them, then drag staged cards straight out into browsers, chat apps, or Explorer via native Windows OLE (`SHCreateDataObject` + `DoDragDrop`), or reveal in Explorer in one click.
- **Screen Capture Suite:** Area & Full-Screen capture with built-in Canvas Markup Editor (Arrow, Box, Pen, Blur/Pixelate redaction, Text, Undo/Redo → Copy / Save / Send to Shelf), offline **Windows OCR** (`Windows::Media::Ocr`), pure-Rust **QR Code Scanner**, **11×11 Magnified Color Picker Loupe** (HEX/RGB/HSL + swatches), and native **Screen Recorder** to hardware H.264 `.mp4` (Media Foundation) or `.gif` with live `● 0:14 | MP4 | ■ Stop` pill HUD.
- **Notes, Pomodoro Timer, Stopwatch & Natural-Language Reminders:** Multi-folder Markdown-lite notes with interactive checklists, circular ring card switching between **Pomodoro Countdown** (`5m / 15m / 25m / 45m`, `+1m`, gentle Web Audio chime) and **Stopwatch** (with lap splits & 0% idle CPU when collapsed), plus offline natural-language reminders (`"Call mum tomorrow at 9"`, `"Review PR in 25 min"`) with `+5m` snooze.
- **Offline Text Tools:** `UPPER`, `lower`, `Title`, `camelCase`, `snake_case`, `kebab-case`, whitespace clean, sort/dedup, JSON pretty/minify, URL & Base64 codec, SHA-256 hash, and live `chars / words / lines / bytes` stats.
- **Quick Toggles, Keep Awake (Manual + Auto App Rules), Weather, Command Bar, Settings Backup & Local BYOK AI Chat:** Native Windows Wi-Fi & Bluetooth toggles, **Keep Awake / Caffeine Mode** (`∞ · 30m · 1h · 2h` + **Auto** presentation/meeting guard for PowerPoint, Zoom, Teams, OBS, VLC, and mpv via thread-bound Win32 `SetThreadExecutionState` with RAII reset), Windows Dark/Light Mode switch, DDC/CI + WMI display brightness bar, 1-click **JSON Settings & Dock Backup Export/Import** (excluding DPAPI keys), keyless Open-Meteo 7-day Weather forecast, live-rebindable **Command Bar** (`Alt+Space`), and streaming OpenAI-compatible **BYOK AI Chat** (**Gemini**, **OpenAI**, **OpenRouter**, **Groq**, **DeepSeek**, **Ollama**, **LM Studio**) with Windows DPAPI-encrypted keys.
- **Built-In Rate-Limit-Free SHA-256 Verified Auto-Updater:** Resolves releases via zero-quota GitHub redirect + `SHA256SUMS.txt` CDN manifest (never hitting `api.github.com` HTTP 403 limits), matches your exact installation type (`.msi`, `*-setup.exe`, or portable `.exe`), verifies SHA-256 digests, and upgrades cleanly in 1 click via native UAC `ShellExecuteW` or atomic NTFS swap.

---

## Installation

### Download Installer or Portable Binary (Recommended)
Grab the latest release from the [**GitHub Releases page**](https://github.com/thimira20011/windows-dynamic-island/releases/latest):

| Package | Best For | Filename |
| :--- | :--- | :--- |
| **MSI Installer** | System-wide install (`C:\Program Files\`) | `windows-dynamic-island-v1.6.0-x64.msi` |
| **NSIS Setup** | Per-user install (no admin needed) | `windows-dynamic-island-v1.6.0-x64-setup.exe` |
| **Portable `.exe`** | Run anywhere with zero installation | `windows-dynamic-island-v1.6.0-windows-x64.exe` |

> **Note:** Windows 10 & 11 include Microsoft Edge WebView2 out of the box. Future updates appear right inside **Settings** with 1-click SHA-256 verified installation.

### Build From Source
**Prerequisites:** Windows 10/11, Rust `1.85+` (`x86_64-pc-windows-msvc`), Node.js `22+`.

```powershell
# 1. Install and build the embedded React frontend
npm --prefix ui ci
npm --prefix ui run build

# 2. Build the optimized standalone release executable
cargo build --release -p windows-dynamic-island

# Output:
.\target\release\windows-dynamic-island.exe
```

---

## Gestures & Shortcuts

| Action | Gesture / Shortcut |
| :--- | :--- |
| **Open / Expand Island** | Hover the compact pill (or bump the top `4px` edge when Browser Dodge/Tuck is active) |
| **Pin / Unpin Hub** | Click the compact pill, click the pin icon, or right-click the System Tray icon |
| **Instant Volume, Play/Pause & Quick Menu** | **Scroll mouse wheel** over the compact pill for live Volume HUD; **middle-click** to Play/Pause; **right-click** for instant Quick Menu |
| **Instant Click-Through** | **Hold `Alt`** anytime to retract the pill and click tabs underneath |
| **Open Command Bar** | `Alt + Space` *(customizable in Settings: `Ctrl+Space`, `Ctrl+Shift+Space`, `Alt+K`, `Off`)* |
| **Quick Tool Hotkeys** | Customizable per-tool in Settings (defaults: `Alt+Shift+S` Area · `O` OCR · `M` Mic Mute · `V` Clipboard · `A` Switch Audio, or `Off`) |
| **Stage Files on Shelf** | Drag files from File Explorer onto the top bezel |
| **Dismiss Hub / Modal** | `Esc` |

---

## AI Coding Agent Hook Integration

Push live task progress or approval alerts from **Claude Code**, **Codex**, or any local build script over loopback (`127.0.0.1` only):

```powershell
# Show active agent step in the compact pill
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

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the complete technical deep-dive (3-state focus machine, resource budgets, and SQLite schema).

```mermaid
flowchart LR
    UI["ui/ (React 19 · TS · Tailwind v4)<br/>Zero-Rerender Spring SVG · Wavy Media · Lazy Tabs"] <--> IPC["Tauri v2 Typed IPC & Events"]
    IPC <--> Host["src-tauri/ (Win32 / WinRT FFI)<br/>DWM · AppBar · SMTC · WASAPI · OCR · OLE · Updater"]
    Host --> Core["crates/island-core (#![deny(unsafe_code)])<br/>SQLite WAL · ActivityQueue · Lyrics · Calc · AI · Semver"]
```

| Crate / Folder | Responsibility |
| :--- | :--- |
| `crates/island-core` | `#![deny(unsafe_code)]` pure domain logic: WAL SQLite migrations, `ActivityQueue`, LRC & agent parsers, math/unit evaluator, Open-Meteo & BYOK AI SSE clients, QR/GIF codecs, and SHA-256 release verification. |
| `src-tauri` | Thin Windows host: borderless DWM overlay, Browser Tab Bar Protection (`SmartDodge` / `SHAppBarMessage` / `AutoTuck`), WebView2 `Low` memory management, SMTC media, WASAPI callbacks/metering/mic-mute, `RegNotifyChangeKeyValue` privacy watcher, OLE File Shelf, and `ShellExecuteW` self-updater. |
| `ui` | Self-hosted WOFF2-only `Plus Jakarta Sans` + `JetBrains Mono` bundle, lazy-loaded tabs, OLED/Glass/Daylight tokens, and zero-rerender spring & wave animations. |

---

## Development, Testing & Publishing

```powershell
# Frontend typecheck, Vitest unit tests, and production bundle
npm --prefix ui run typecheck
npm --prefix ui test
npm --prefix ui run build

# Rust formatting, strict Clippy (warnings denied), and workspace unit tests
cargo fmt --all -- --check
$env:CARGO_BUILD_WARNINGS = "deny"; cargo clippy --workspace --all-targets
cargo test --workspace
```

**Publishing a new release (maintainers):** Bump the version in `Cargo.toml`, `src-tauri/tauri.conf.json`, and `ui/package.json`, commit, and push a `v*` tag (`git tag v1.3.1 && git push origin v1.3.1`). [`.github/workflows/release.yml`](.github/workflows/release.yml) runs the full verification gate and atomically publishes the portable `.exe`, NSIS installer, MSI installer, and `SHA256SUMS.txt` so all installed copies receive the update in one click.

---

## License

Licensed under the [MIT License](LICENSE).
