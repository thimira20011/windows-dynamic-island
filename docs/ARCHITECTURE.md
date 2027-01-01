# Architecture & Resource Optimization Guide

This document explains how **Windows Dynamic Island** achieves native Windows 10/11 overlay behavior, zero-focus-stealing interaction, security-first local persistence, OLED hardware safety, and minimal background CPU/RAM consumption.

---

## 1. Crate Boundaries & Safety Invariants

The repository uses a **2-crate Cargo workspace** to isolate all Win32/WinRT `unsafe` FFI from pure domain logic:

- **`crates/island-core` (`#![deny(unsafe_code)]`)**
  - Contains all pure domain models (`IslandSettings`, `IslandShape`, `IslandAnchor`, `HomeTileId`, `ToolHotkeys`, `KeepAwakeSnapshot`, `PowerAlertTracker`, `TelemetrySamplePlan`, `ProfileBackup`, `CalendarEvent`, `UpcomingMeeting`, `decide_telemetry_plan`, `decode_volume_drive_letters`, `is_keep_awake_app_exe`, `pick_next_audio_device_index`, `parse_hotkey_chord`), priority queue (`ActivityQueue`), shared HTTP connection pool (`shared_http_client`), RFC-5545 `.ics` calendar feed parser, LRC lyrics parser & LRCLIB client, Open-Meteo weather client, OpenAI-compatible SSE streaming client (HTTPS enforced for all non-loopback endpoints), zero-rate-limit GitHub Releases redirect & `SHA256SUMS.txt` manifest parser, Claude Code / Codex JSONL parser, natural-language reminder parser, offline Text Tools, QR/GIF codecs, and WAL-mode SQLite persistence (`IslandStore`, schema v4 with secondary indexes, `prepare_cached` hot queries, capped `512 KB` page cache + `512 KB` WAL limit + `mmap_size = 0`, and `PRAGMA shrink_memory` idle release).
  - Compiles and runs unit tests in milliseconds with zero OS handles or GUI dependencies.
- **`src-tauri` (Windows Platform Host)**
  - Modularized into focused platform adapters (`window.rs`, `media_smtc.rs`, `audio.rs`, `stats.rs`, `monitors.rs`, `scheduler.rs`, `clipboard_win.rs`, `capture.rs`, `toggles.rs`, `updater_win.rs`, `crypto.rs`, `state.rs`) and domain-grouped IPC command modules (`src-tauri/src/commands/{mod,media,clipboard,notes,capture,system,ai}.rs`).
  - Enforces workspace-wide strict lints: `unwrap_used = "deny"`, `panic = "deny"`, `await_holding_lock = "deny"`, `undocumented_unsafe_blocks = "deny"`, and `unsafe_op_in_unsafe_fn = "deny"`.
  - Every Win32/COM resource (`HKEY`, `HICON`, `HGLOBAL`, `Clipboard`, `COINIT_MULTITHREADED`, `MFStartup`, `HDC`, `HBITMAP`, SMTC event tokens) is wrapped in a deterministic RAII `Drop` guard.
  - Runs on a capped 2-worker Tokio runtime (`worker_threads(2)`, `max_blocking_threads(8)`) with a native Win32 single-instance mutex (`Local\WindowsDynamicIsland.SingleInstance.v1`, `--relaunch` handover) and a single root `CancellationToken` for leak-free shutdown.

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
| **Async Runtime & WebView2** (`lib.rs`, `tauri.conf.json`, `window.rs`) | Capped 2-worker Tokio pool, single-renderer WebView2 (`--renderer-process-limit=1`, `48 MB` V8 cap, `1 MB` HTTP/media cache cap) inherited by `capture-overlay`, `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` after 6s collapsed, `ICoreWebView2_3::TrySuspend` on fullscreen/lock, SQLite `shrink_memory`, `CommandIndex::evict_cache`, and 10s-debounced `SetProcessWorkingSetSize` trimming across BOTH the Rust host AND owned `msedgewebview2.exe` child process tree (`CreateToolhelp32Snapshot`) | Ultra-low idle working set & zero duplicate renderers |
| **Clipboard, Power & USB Listener** (`clipboard_win.rs`, `commands/clipboard.rs`) | Blocking `GetMessageW` on an unshown 0×0 `WS_POPUP` sink window subscribed to `WM_CLIPBOARDUPDATE`, `WM_POWERBROADCAST` (waking telemetry in <1 ms for instant charger alerts), and `WM_DEVICECHANGE` (USB volume connect/remove HUDs); single-open atomic clipboard read, optional auto-expire (`Off/1h/24h/7d`), lazy list hydration + unmount on collapse | **0.00%** idle CPU, instant hardware HUDs, minimal JS heap |
| **Calendar `.ics` Watcher** (`monitors.rs`, `calendar.rs`) | Zero-thread async Tokio task sleeping indefinitely when `calendar_ics_url` is unset (0 network calls, 0 cached events); 15-min SQLite KV cache with 2 MiB body cap when enabled | **0.00%** idle CPU / **0 B** when unused |
| **Downloads Watcher** (`monitors.rs`) | Kernel `ReadDirectoryChangesW` via `notify` | **0.00%** when idle |
| **AI Coding Agent Watcher** (`monitors.rs`) | Kernel `ReadDirectoryChangesW` + hardened `127.0.0.1:47821` loopback webhook | **0.00%** when idle |
| **Privacy & VPN Monitor** (`monitors.rs`) | Event-driven `RegNotifyChangeKeyValue` mic/webcam watcher (<5 ms latency); VPN & PnP Bluetooth battery polled only while active | **0.00%** idle privacy CPU |
| **Reminders, Timer & Keep Awake** (`scheduler.rs`) | Caches next pending reminder timestamp in memory, owns thread-bound `SetThreadExecutionState` (RAII reset on expiry/exit) for Caffeine mode, and parks on an `mpsc` channel up to `30s`; Stopwatch runs purely via timestamp deltas with `100ms` display tick only while visible | **0 SQLite queries** while idle, 0 extra OS threads |
| **SMTC Media Worker** (`media_smtc.rs`) | WinRT event callbacks push directly onto the worker `mpsc` channel (<1 ms response); downscales album art to `160×160` JPEG | Near-zero idle wakeups & tiny image heap |
| **Adaptive Telemetry & Power HUD** (`stats.rs`) | `decide_telemetry_plan` skips `GetSystemTimes`, `GlobalMemoryStatusEx`, and `GetIfTable2` whenever collapsed/sleeping on laptops (4s idle battery saver), while `PowerAlertTracker` emits instant AC plug-in/unplug/low/full micro-HUDs; `1 Hz` while expanded | ~90–98% fewer collapsed OS queries & IPC emits |
| **WASAPI Audio, Switcher & Mixer** (`audio.rs`) | Event-driven `IAudioEndpointVolumeCallback` hardware HUD, 1-click `CycleDefaultDeviceWithHud` endpoint cycling, on-demand Per-App `IAudioSessionManager2` mixer, peak meter gated strictly on `is_wave_meter_needed()` | 0% peak-meter load when paused/hidden |
| **Overlay, Multi-Monitor Follow & Micro-HUDs** (`window.rs`) | Proximity-adaptive polling (`10 Hz` away / `40 Hz` near top bezel), Left/Center/Right anchor + optional **Follow Active Display** (450 ms hysteresis), Browser Tab Bar Protection (`SmartDodge` / `SHAppBarMessage` / `AutoTuck`), zero-alloc Caps Lock & `GetKeyboardLayout` language HUD | Minimal wakeups, 0 steady-state allocations |
| **Command Bar & Hotkeys** (`command_bar.rs`) | Lazy Start Menu `.lnk` scanner with zero-allocation ASCII search + blocking `GetMessageW` Win32 `RegisterHotKey` thread supporting live per-tool rebinding | **0.00%** idle CPU, 0 ms cold startup |
| **Frontend Bundle & Rendering** (`ui/`) | `React.lazy` code-splitting for CaptureOverlay + all 9 tabs, 5 pure-SVG island silhouettes (`notchGeometry.ts`), conditional Glass `<pattern>`/`<path>` mounting on OLED Black, WOFF2-only fonts, on-demand `will-change` compositor promotion | Fast startup, 0% RAF CPU at rest |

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
- **Verified zero-PowerShell, rate-limit-free self-updater (`updater.rs`, `updater_win.rs`):** Checks latest releases via zero-quota `HEAD /releases/latest` redirect + `SHA256SUMS.txt` CDN manifest (never burning `api.github.com`'s 60 req/hr unauthenticated IP rate limit), enforces official GitHub Release URLs, verifies SHA-256 digests before execution, stages uniquely named files inside `%LOCALAPPDATA%\dev.thimira.windows-dynamic-island\updates\` (`create_new`), and upgrades via UAC-aware `ShellExecuteW` (`.msi` / NSIS) or pure-Rust atomic NTFS `.exe` swap.
- **Network calls:** Zero unprompted weather/geolocation calls on startup (loads locally cached SQLite weather until the user opens Weather). Optional startup update check is configurable in Settings (`Auto-Check Updates`). Other network requests are strictly on-demand: LRCLIB synced lyrics (permanently cached), Open-Meteo weather (30-min cache), and user-configured BYOK AI providers.
