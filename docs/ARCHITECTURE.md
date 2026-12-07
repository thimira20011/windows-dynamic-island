# Architecture & Resource Optimization Guide

This document explains how **Windows Dynamic Island** achieves native Windows 10/11 overlay behavior, zero-focus-stealing interaction, OLED hardware safety, and minimal background CPU/RAM consumption.

---

## 1. Crate Boundaries & Safety Invariants

The repository uses a **2-crate Cargo workspace** to isolate all Win32/WinRT `unsafe` FFI from business logic:

- **`crates/island-core` (`#![deny(unsafe_code)]`)**
  - Contains all pure domain models, damped harmonic spring math, priority queue (`ActivityQueue`), LRC lyrics parser & LRCLIB client, Claude Code / Codex JSONL parser, offline Text Tools, and WAL-mode SQLite persistence (`IslandStore`).
  - Compiles and runs unit tests in milliseconds with zero OS handles or GUI dependencies.
- **`src-tauri` (Windows Platform Host)**
  - Enforces workspace-wide strict lints: `unwrap_used = "deny"`, `panic = "deny"`, `await_holding_lock = "deny"`, `undocumented_unsafe_blocks = "deny"`, and `unsafe_op_in_unsafe_fn = "deny"`.
  - Every Win32/COM resource (`HKEY`, `HICON`, `HGLOBAL`, `Clipboard`, `COINIT_MULTITHREADED`, SMTC event tokens) is wrapped in a deterministic RAII `Drop` guard.
  - All background threads and Tokio tasks share a single root `CancellationToken` for clean, leak-free shutdown.

---

## 2. Win32 Borderless Overlay & 3-State Focus Machine

Located in `src-tauri/src/window.rs`:

### Eliminating Windows 11 Borders Without Classic GDI Titlebar Glitches
1. **`GWL_STYLE` normalization:** Strips `WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX` and sets pure `WS_POPUP`.
2. **DWM border suppression (keeping DWM active):** Applies `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND` and `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` (`0xFFFFFFFE`). Importantly, `DWMNCRP_DISABLED` is **not** set — disabling DWM non-client rendering causes Windows to paint a legacy classic GDI caption bar strip whenever a WebView2 window activates.
3. **Stable `WS_EX_LAYERED`:** Keeps `WS_EX_LAYERED` enabled and toggles only `WS_EX_TRANSPARENT` and `WS_EX_NOACTIVATE` *without* `SWP_FRAMECHANGED` so Windows never fires spurious `WM_NCPAINT` or `WM_NCCALCSIZE` redraws.

### 3-State Focus Machine
| State | `GWL_EXSTYLE` Bits | Behavior |
| :--- | :--- | :--- |
| **`Passthrough`** | `WS_EX_NOACTIVATE \| WS_EX_TRANSPARENT` | Cursor outside pill bounds; all clicks pass straight through to windows underneath. |
| **`NonActivatingInteractive`** | `WS_EX_NOACTIVATE` | Cursor over pill/panel; clicking media controls, custom `FluidSlider` bars, dock icons, or clipboard entries works **without stealing keyboard focus**. |
| **`ExplicitTyping`** | *(neither set)* | Entered *only* when focusing an explicit text control (`<input type="text|search">`, `<textarea>`, `<select>`). On blur, `Escape`, collapse, or clipboard paste, `WS_EX_NOACTIVATE` is restored and focus returns to `last_external_hwnd`. |

---

## 3. Resource & Power Efficiency Budget

Every subsystem is designed to stay near **0% idle CPU** and avoid unnecessary wakeups:

| Subsystem | Mechanism | Idle CPU Profile |
| :--- | :--- | :--- |
| **Clipboard Listener** (`clipboard_win.rs`) | Blocking `GetMessageW` on hidden `HWND_MESSAGE` subscribed to `WM_CLIPBOARDUPDATE` | **0.00%** (kernel-driven) |
| **Downloads Watcher** (`monitors.rs`) | Kernel `ReadDirectoryChangesW` via `notify` | **0.00%** when idle |
| **AI Coding Agent Watcher** (`monitors.rs`) | Kernel `ReadDirectoryChangesW` + `tokio::net::TcpListener` on `127.0.0.1:47821` | **0.00%** when idle |
| **Spring Morph & Liquid Wave** (`App.tsx`, `LiquidWave.tsx`) | `requestAnimationFrame` drives DOM SVG refs directly (zero React re-renders) and cancels immediately when settled or silent | **0.00%** when settled/silent |
| **Cursor Hit-Tester** (`window.rs`) | Proximity-adaptive polling: `12.5 Hz` (`80 ms`) when cursor `y > 180px`, `40 Hz` (`25 ms`) near the top bezel | Minimal wakeups |
| **Telemetry & SMTC** (`stats.rs`, `media_smtc.rs`) | Change-gated IPC emissions (suppresses duplicate JSON payloads); SMTC uses WinRT event callbacks | Near-zero serialization overhead |
| **WASAPI Audio** (`audio.rs`) | Sleeps `2.5s` between background checks; refreshes immediately when panel expands or volume changes | Negligible |
| **Icons & Synced Lyrics** (`dock.rs`, `db.rs`) | Extracted/fetched once and cached permanently in SQLite | Zero repeat I/O or network calls |

---

## 4. OLED Hardware Burn-In Mitigations

OLED monitors experience uneven subpixel wear primarily from static high-luminance elements (white borders, bright icons, and static clocks):
- **True `#000000` Shell (`SurfaceMaterial::OledBlack`):** Keeps background OLED subpixels physically powered off.
- **Hidden Collapsed Hairline:** Disables the 1px contour border when collapsed in OLED Black mode.
- **Micro Pixel Shift (`±2px`):** Shifts compact pill contents across a 6-point orbit every 60 seconds.
- **Idle Auto-Dim / Stealth Whisper Collapse:** After `15s`, `30s`, or `60s` of inactivity, dims pill elements to `36%` luminance or collapses into an ultra-thin `6px` dark bezel indicator until hovered or a live activity triggers.

---

## 5. Local Storage & Privacy

- **Database path:** `%LOCALAPPDATA%\dev.thimira.windows-dynamic-island\island.db` (SQLite `WAL` mode with `PRAGMA user_version` migrations).
- **Clipboard privacy:** Checks `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory` before reading clipboard text so password managers (1Password, Bitwarden, KeePass) are never logged.
- **Network calls:** Strictly opt-in/on-demand (only keyless `lrclib.net` when synced lyrics are enabled and a track is not yet cached locally).
