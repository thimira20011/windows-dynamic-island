# Architecture & Resource Optimization Guide

This document explains how **Windows Dynamic Island** achieves native Windows 10/11 overlay behavior, zero-focus-stealing interaction, security-first local persistence, OLED hardware safety, and minimal background CPU/RAM consumption.

---

## 1. Crate Boundaries & Safety Invariants

The repository uses a **2-crate Cargo workspace** to isolate all Win32/WinRT `unsafe` FFI from pure domain logic:

- **`crates/island-core` (`#![deny(unsafe_code)]`)**
  - Contains all pure domain models, priority queue (`ActivityQueue`), shared HTTP connection pool (`shared_http_client`), LRC lyrics parser & LRCLIB client, Open-Meteo weather client, OpenAI-compatible SSE streaming client (HTTPS enforced for all non-loopback endpoints), GitHub release & `SHA256SUMS.txt` parser, Claude Code / Codex JSONL parser, natural-language reminder parser, offline Text Tools, QR/GIF codecs, and WAL-mode SQLite persistence (`IslandStore`, schema v4 with secondary indexes and capped 2 MB page cache).
  - Compiles and runs unit tests in milliseconds with zero OS handles or GUI dependencies.
- **`src-tauri` (Windows Platform Host)**
  - Modularized into focused platform adapters (`window.rs`, `media_smtc.rs`, `audio.rs`, `stats.rs`, `monitors.rs`, `scheduler.rs`, `clipboard_win.rs`, `capture.rs`, `toggles.rs`, `updater_win.rs`, `crypto.rs`, `state.rs`) and domain-grouped IPC command modules (`src-tauri/src/commands/{mod,media,clipboard,notes,capture,system,ai}.rs`).
  - Enforces workspace-wide strict lints: `unwrap_used = "deny"`, `panic = "deny"`, `await_holding_lock = "deny"`, `undocumented_unsafe_blocks = "deny"`, and `unsafe_op_in_unsafe_fn = "deny"`.
  - Every Win32/COM resource (`HKEY`, `HICON`, `HGLOBAL`, `Clipboard`, `COINIT_MULTITHREADED`, `MFStartup`, `HDC`, `HBITMAP`, SMTC event tokens) is wrapped in a deterministic RAII `Drop` guard.
  - Runs on a capped 2-worker Tokio runtime (`worker_threads(2)`, `max_blocking_threads(8)`) with a single root `CancellationToken` for leak-free shutdown.

---

## 2. Win32 Borderless Overlay & 3-State Focus Machine

Located in `src-tauri/src/window.rs`:

### Eliminating Windows 11 Borders Without Classic GDI Titlebar Glitches
1. **`GWL_STYLE` normalization:** Strips `WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX` and sets pure `WS_POPUP`.
2. **DirectComposition & DWM border suppression:** Uses `noRedirectionBitmap: true` (`WS_EX_NOREDIRECTIONBITMAP`) paired with `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND`, `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` (`0xFFFFFFFE`), and `DWMWA_NCRENDERING_POLICY = DWMNCRP_DISABLED` to eliminate both Windows 11's 1px DWM border and rounded top corners while anchored flush at `y = 0`.
3. **Stable `WS_EX_LAYERED`:** Keeps `WS_EX_LAYERED` enabled and toggles only `WS_EX_TRANSPARENT` and `WS_EX_NOACTIVATE` *without* `SWP_FRAMECHANGED` so Windows never fires spurious `WM_NCPAINT` or `WM_NCCALCSIZE` redraws.

### 3-State Focus Machine
| State | `GWL_EXSTYLE` Bits | Behavior |
| :--- | :--- | :--- |
| **`Passthrough`** | `WS_EX_NOACTIVATE \| WS_EX_TRANSPARENT` | Cursor outside pill bounds; all clicks pass straight through to windows underneath. |
| **`NonActivatingInteractive`** | `WS_EX_NOACTIVATE` | Cursor over pill/panel; clicking media controls, custom `FluidSlider` bars, dock icons, or clipboard entries works **without stealing keyboard focus**. |
| **`ExplicitTyping`** | *(neither set)* | Entered *only* when focusing an explicit text control (`<input type="text|search">`, `<textarea>`, `<select>`). On blur, `Escape`, collapse, or clipboard paste, `WS_EX_NOACTIVATE` is restored and focus returns to `last_external_hwnd`. |

---

## 3. Resource & Power Efficiency Budget

Every subsystem coordinates through lock-free `RuntimeFlags` (`island_hidden`, `island_expanded`, `stealth_collapsed`, `media_playing`, `liquid_wave_enabled`, `show_network_speed`) so idle wakeups and memory overhead stay minimal:

| Subsystem | Mechanism | Idle CPU / RAM Profile |
| :--- | :--- | :--- |
| **Async Runtime & WebView2** (`lib.rs`, `tauri.conf.json`) | Capped 2-worker Tokio pool + WebView2 `additionalBrowserArgs` disabling unused Edge OOUI/SmartScreen/Translate features + working-set trim on fullscreen hide, stealth collapse, and capture close | Low baseline RAM & thread stacks |
| **Clipboard Listener** (`clipboard_win.rs`) | Blocking `GetMessageW` on hidden `HWND_MESSAGE` subscribed to `WM_CLIPBOARDUPDATE`; single-open atomic clipboard read + automatic disk eviction of old screenshot PNGs | **0.00%** (kernel-driven) |
| **Downloads Watcher** (`monitors.rs`) | Kernel `ReadDirectoryChangesW` via `notify` | **0.00%** when idle |
| **AI Coding Agent Watcher** (`monitors.rs`) | Kernel `ReadDirectoryChangesW` + hardened `127.0.0.1:47821` loopback webhook | **0.00%** when idle |
| **Privacy & VPN Monitor** (`monitors.rs`) | Pauses while hidden behind fullscreen apps; VPN polled every `10s` with a reused `16 KB` adapter buffer | Negligible |
| **Reminders & Timer Scheduler** (`scheduler.rs`) | Caches next pending reminder timestamp in memory and parks on an `mpsc` channel up to `30s` | **0 SQLite queries** while idle |
| **SMTC Media Worker** (`media_smtc.rs`) | WinRT event callbacks push directly onto the worker `mpsc` channel (<1 ms response); idle safety timeout `3000 ms` | Near-zero idle wakeups |
| **Telemetry Worker** (`stats.rs`) | `1 Hz` while expanded; `2–4s` with `HH:MM` signature & `512 B/s` network deadband while collapsed; `0 IPC` when hidden or in OLED stealth | ~85–98% fewer collapsed IPC emits |
| **WASAPI Audio** (`audio.rs`) | Peak meter gated strictly on `is_wave_meter_needed()`; device enumeration cached (`12s`) while volume polls stay lightweight (`3s`) | 0% peak-meter load when paused/hidden |
| **Cursor Hit-Tester** (`window.rs`) | Proximity-adaptive polling: `10 Hz` (`100 ms`) away from bezel, `40 Hz` (`25 ms`) near top bezel; monitor rect cached `6s`, style recovery `2.5s` | Minimal wakeups |
| **Frontend Bundle & Rendering** (`ui/`) | `React.lazy` code-splitting for CaptureOverlay + all 9 tabs, WOFF2-only Latin/Latin-Ext fonts (~300 KB saved), on-demand `will-change` compositor promotion, synchronous JS text stats, binary IPC `Blob` URL for screen capture | Fast startup, 0% RAF CPU at rest |

---

## 4. OLED Hardware Burn-In Mitigations

OLED monitors experience uneven subpixel wear primarily from static high-luminance elements (white borders, bright icons, and static clocks):
- **True `#000000` Shell (`SurfaceMaterial::OledBlack`):** Keeps background OLED subpixels physically powered off with collapsed drop-shadow and 1px hairline disabled.
- **Micro Pixel Shift (`±2px`):** Shifts compact pill contents across a 6-point orbit every 60 seconds (paused automatically during fullscreen hide).
- **Idle Auto-Dim / Stealth Whisper Collapse:** After `15s`, `30s`, or `60s` of inactivity, dims pill elements to `36%` luminance or collapses into an ultra-thin `6px` dark bezel indicator and trims working set until hovered or a live activity triggers.

---

## 5. Security, Local Storage & Privacy

- **Database path:** `%LOCALAPPDATA%\dev.thimira.windows-dynamic-island\island.db` (SQLite `WAL` mode, schema v4 with indexes on reminders, clipboard order, AI thread messages, and notes).
- **Clipboard privacy:** Opens the clipboard once under a single lock and checks `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory`, `CanUploadToCloudClipboard`, and `Clipboard Viewer Ignore` before capturing text or images so password managers (1Password, Bitwarden, KeePass) are never logged.
- **BYOK AI key security:** API keys are encrypted at rest via Windows DPAPI (`CryptProtectData`) with application-specific entropy (`dev.thimira.windows-dynamic-island:dpapi:v1`) and volatile zeroization of plaintext buffers. Remote endpoints strictly require `https://` (only loopback hosts allow `http://`), and `test_ai_connection` only attaches the stored DPAPI key when the tested URL shares the exact same origin as the saved endpoint.
- **Hardened local agent webhook (`127.0.0.1:47821`):** Rejects browser requests (`Origin` / `Sec-Fetch-Site` headers), enforces a strict loopback `Host` allowlist (`127.0.0.1`, `localhost`, `[::1]`), and reads chunked HTTP bodies up to `Content-Length` (capped at `32 KB`).
- **Verified zero-PowerShell self-updater (`updater_win.rs`):** Enforces official GitHub Release URLs, downloads and verifies the release's `SHA256SUMS.txt` checksum before execution, stages uniquely named files inside `%LOCALAPPDATA%\dev.thimira.windows-dynamic-island\updates\` (`create_new`), and performs a pure-Rust atomic NTFS `.exe` rename/swap (zero PowerShell scripts, zero `%TEMP%` staging).
- **Network calls:** Zero unprompted weather/geolocation calls on startup (loads locally cached SQLite weather until the user opens Weather). Optional startup update check is configurable in Settings (`Auto-Check Updates`). Other network requests are strictly on-demand: LRCLIB synced lyrics (permanently cached), Open-Meteo weather (30-min cache), and user-configured BYOK AI providers.
