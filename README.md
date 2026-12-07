# Windows Dynamic Island

A lightweight, standalone Windows Dynamic Island desktop widget written in pure Rust using [`eframe`](https://github.com/emilk/egui) / `egui` and the official Microsoft [`windows`](https://github.com/microsoft/windows-rs) crate — no Node.js, bundler, or WebView2 runtime required.

## Features

- **Frameless transparent overlay:** Fixed transparent `420×140` logical-px canvas centered horizontally at the top of the primary monitor (`y = 8px`), DPI-aware across 100%–200%+ scaling.
- **Native Win32 window behavior:**
  - Always-on-top (`HWND_TOPMOST`)
  - Hidden from the Windows taskbar and Alt+Tab (`WS_EX_TOOLWINDOW`, stripping `WS_EX_APPWINDOW`)
  - Non-activating (`WS_EX_NOACTIVATE`) so clicking media controls never steals keyboard focus
  - Dynamic click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED`) outside the active pill bounds with global `GetCursorPos` hit-testing so hover detection works reliably while clicks pass through transparent areas
- **Spring-physics animation:** Sub-stepped damped harmonic oscillator smoothly animating between the `180×36px` compact pill and `360×96px` expanded card on hover or click (click to pin/unpin; hover leave collapses after a short grace period).
- **Windows SMTC Media Integration:** Background `COINIT_MULTITHREADED` WinRT worker connected to `GlobalSystemMediaTransportControlsSessionManager` (`Windows::Media::Control`) displaying live track title, artist, playback state, animated equalizer, and Previous / Play-Pause / Next controls.
- **Idle Clock & System Telemetry Fallback:** When no media is playing, smoothly displays local time/date alongside real-time CPU % (`GetSystemTimes`) and RAM usage (`GlobalMemoryStatusEx`).

## Build & Run on Windows

### Prerequisites
- Rust toolchain (`rustup`, MSVC target `x86_64-pc-windows-msvc`)
- Windows 10 or Windows 11

### Run (Debug)
```powershell
cargo run
```

### Build Standalone Release `.exe`
```powershell
cargo build --release
```
The optimized standalone executable will be generated at:
```text
target\release\windows-dynamic-island.exe
```

### Run Tests
```powershell
cargo test
```

## Architecture

- `src/main.rs` — Entry point configuring the frameless, transparent, always-on-top `eframe` viewport.
- `src/app.rs` — Core `eframe::App` loop coordinating hover/pin state, dynamic mouse passthrough, spring stepping, and adaptive repaint pacing.
- `src/spring.rs` — Sub-stepped damped harmonic oscillator (`Spring` and `IslandAnimation`) driving smooth pill expansion and contraction.
- `src/ui.rs` — Pure vector `egui::Painter` renderer for compact/expanded media cards, animated equalizer, idle clock, and CPU/RAM bars.
- `src/media/` — Dedicated MTA COM worker subscribed to Windows SMTC (`GlobalSystemMediaTransportControlsSessionManager`) events and transport controls.
- `src/platform/` — Win32 `HWND` controller (`WS_EX_TOOLWINDOW`, `HWND_TOPMOST`, `WS_EX_NOACTIVATE`, DPI-aware top-center placement, and dynamic `WS_EX_TRANSPARENT` click-through).
- `src/stats/` — 1 Hz background telemetry poller using `GetSystemTimes`, `GlobalMemoryStatusEx`, and `chrono::Local`.

## Controls

- **Hover** over the top pill to expand smoothly; move the mouse away to collapse.
- **Click** the pill body to pin/unpin the expanded card.
- **Media controls** (`Prev` / `Play-Pause` / `Next`) operate directly on the active Windows SMTC media session without stealing focus.
- **Close (`×`)** button in the top-right corner of the expanded card exits the widget cleanly.

## License

Licensed under the [MIT License](LICENSE).
