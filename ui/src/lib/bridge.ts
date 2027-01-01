import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  DEFAULT_SETTINGS,
  type Activity,
  type AiMessage,
  type AiProviderConfig,
  type AiStreamEvent,
  type AiThread,
  type AppAudioSession,
  type AudioState,
  type BootstrapPayload,
  type CalcResult,
  type CaptureMode,
  type CaptureRect,
  type CaptureSession,
  type ClipboardItem,
  type ColorSwatch,
  type CommandAppEntry,
  type HitRect,
  type ImportBackupResult,
  type IslandSettings,
  type KeepAwakeSnapshot,
  type LyricLine,
  type MediaCommand,
  type MediaSnapshot,
  type MonitorDescriptor,
  type NoteFolder,
  type NoteItem,
  type PinnedApp,
  type QrScanResult,
  type QuickTogglesState,
  type RecordingFormat,
  type RecordingStatus,
  type ReminderItem,
  type ShelfItem,
  type StatusHudEvent,
  type SystemTelemetry,
  type TextStats,
  type TextTransformKind,
  type TimerSnapshot,
  type UpdateInfo,
  type VolumeHudEvent,
  type WeatherLocation,
  type WeatherSnapshot,
} from "../types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function browserPreviewBootstrap(): BootstrapPayload {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  const ss = String(now.getSeconds()).padStart(2, "0");
  return {
    settings: DEFAULT_SETTINGS,
    media: {
      title: "Midnight Drive",
      artist: "Neon Harbor",
      album: "Afterglow",
      sourceApp: "SPOTIFY",
      status: "playing",
      canPlayPause: true,
      canNext: true,
      canPrevious: true,
      canSeek: true,
      positionSecs: 86,
      durationSecs: 214,
      sampledAtMs: Date.now(),
      artworkDataUrl: null,
      accentHex: "#e85d75",
    },
    audio: {
      volumePercent: 62,
      muted: false,
      micMuted: false,
      hasMic: true,
      defaultDeviceId: "dev-1",
      defaultDeviceName: "Speakers",
      devices: [
        { id: "dev-1", name: "Speakers", isDefault: true },
        { id: "dev-2", name: "OLED Monitor Audio", isDefault: false },
      ],
    },
    activity: {
      kind: "media",
      title: "Midnight Drive",
      artist: "Neon Harbor",
      isPlaying: true,
      accentHex: "#e85d75",
    },
    telemetry: {
      cpuPercent: 18,
      ramUsedGb: 9.4,
      ramTotalGb: 16.0,
      ramPercent: 58,
      batteryPercent: 84,
      isCharging: false,
      netDownBps: 1_480_000,
      netUpBps: 145_000,
      timeShort: `${hh}:${mm}`,
      timeFull: `${hh}:${mm}:${ss}`,
      dateLabel: now.toLocaleDateString("en-US", {
        weekday: "short",
        month: "short",
        day: "numeric",
      }),
    },
    clipboard: [
      {
        id: 1,
        kind: "text",
        contentText: "cargo clippy --workspace --all-targets",
        pinned: true,
        createdAt: Date.now() - 60_000,
      },
      {
        id: 2,
        kind: "text",
        contentText: "https://github.com/thimira20011/windows-dynamic-island",
        pinned: false,
        createdAt: Date.now() - 180_000,
      },
    ],
    clipboardCount: 2,
    pinnedApps: [],
    shelfItems: [],
    noteFolders: [
      { id: 1, name: "Note", sortOrder: 0 },
      { id: 2, name: "Ideas", sortOrder: 1 },
      { id: 3, name: "Shopping", sortOrder: 2 },
    ],
    activeNote: {
      id: 1,
      folderId: 1,
      title: "Quick checklist",
      content:
        "[x] Hover top bezel to expand island\n[ ] Drop files into the Shelf tab\n[ ] Try typing a reminder below",
      updatedAt: Date.now(),
    },
    reminders: [],
    timer: {
      running: false,
      remainingSecs: 25 * 60,
      totalSecs: 25 * 60,
      endsAtMs: null,
    },
    keepAwake: {
      active: false,
      durationMins: null,
      endsAtMs: null,
      remainingSecs: null,
      autoApp: null,
    },
    recording: {
      active: false,
      elapsedSecs: 0,
      format: "MP4",
      outputPath: null,
    },
    monitors: [
      {
        id: "DISPLAY1",
        name: "DISPLAY1 (Primary)",
        width: 2560,
        height: 1440,
        isPrimary: true,
      },
    ],
    windowsDarkMode: true,
  };
}

export async function getBootstrapState(): Promise<BootstrapPayload> {
  if (!isTauriRuntime()) return browserPreviewBootstrap();
  return invoke<BootstrapPayload>("get_bootstrap_state");
}

export async function updateSettings(settings: IslandSettings): Promise<IslandSettings> {
  if (!isTauriRuntime()) return settings;
  return invoke<IslandSettings>("update_settings", { settings });
}

export function setHitRegion(rect: HitRect): void {
  if (!isTauriRuntime()) return;
  void invoke("set_hit_region", { rect });
}

export function setTypingFocus(active: boolean): void {
  if (!isTauriRuntime()) return;
  void invoke("set_typing_focus", { active });
}

export function setIslandVisibility(
  expanded: boolean,
  stealth: boolean,
  idleLowMem = false
): void {
  if (!isTauriRuntime()) return;
  void invoke("set_island_visibility", { expanded, stealth, idleLowMem });
}

export function sendMediaCommand(command: MediaCommand): void {
  if (!isTauriRuntime()) return;
  void invoke("send_media_command", { command });
}

export function setAudioVolume(percent: number): void {
  if (!isTauriRuntime()) return;
  void invoke("set_audio_volume", { percent: Math.round(percent) });
}

export function adjustAudioVolume(delta: number): void {
  if (!isTauriRuntime()) return;
  void invoke("adjust_audio_volume", { delta: Math.round(delta) });
}

export function toggleAudioMute(): void {
  if (!isTauriRuntime()) return;
  void invoke("toggle_audio_mute");
}

export function toggleMicMute(): void {
  if (!isTauriRuntime()) return;
  void invoke("toggle_mic_mute");
}

export function setAudioDevice(deviceId: string): void {
  if (!isTauriRuntime()) return;
  void invoke("set_audio_device", { deviceId });
}

export function cycleAudioOutput(): void {
  if (!isTauriRuntime()) return;
  void invoke("cycle_audio_output");
}

export function refreshAudio(): void {
  if (!isTauriRuntime()) return;
  void invoke("refresh_audio");
}

export async function listAudioSessions(): Promise<AppAudioSession[]> {
  if (!isTauriRuntime()) {
    return [
      { pid: 101, name: "Spotify", volumePercent: 78, muted: false, active: true },
      { pid: 202, name: "Chrome", volumePercent: 64, muted: false, active: false },
    ];
  }
  return invoke<AppAudioSession[]>("list_audio_sessions");
}

export async function setAppSessionVolume(
  pid: number,
  percent: number
): Promise<AppAudioSession[]> {
  if (!isTauriRuntime()) return listAudioSessions();
  return invoke<AppAudioSession[]>("set_app_session_volume", {
    pid,
    percent: Math.round(percent),
  });
}

export async function toggleAppSessionMute(pid: number): Promise<AppAudioSession[]> {
  if (!isTauriRuntime()) return listAudioSessions();
  return invoke<AppAudioSession[]>("toggle_app_session_mute", { pid });
}

export async function getSyncedLyrics(
  title: string,
  artist: string,
  album: string,
  durationSecs: number | null
): Promise<LyricLine[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LyricLine[]>("get_synced_lyrics", {
    title,
    artist,
    album,
    durationSecs: durationSecs && durationSecs > 0 ? Math.round(durationSecs) : null,
  });
}

export async function listClipboard(query?: string): Promise<ClipboardItem[]> {
  if (!isTauriRuntime()) return browserPreviewBootstrap().clipboard;
  return invoke<ClipboardItem[]>("list_clipboard", { query: query ?? null });
}

export async function readClipboardImageBytes(id: number): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("read_clipboard_image_bytes", { id });
}

export async function saveClipboardImageFile(id: number): Promise<string> {
  if (!isTauriRuntime()) return "Pictures/Screenshots/preview.png";
  return invoke<string>("save_clipboard_image_file", { id });
}

export async function sendClipboardImageToShelf(id: number): Promise<ShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ShelfItem[]>("send_clipboard_image_to_shelf", { id });
}

export async function pasteClipboardItem(text: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("paste_clipboard_item", { text });
}

export async function pasteClipboardImage(id: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("paste_clipboard_image", { id });
}

export async function toggleClipboardPin(id: number): Promise<ClipboardItem[]> {
  if (!isTauriRuntime()) return browserPreviewBootstrap().clipboard;
  return invoke<ClipboardItem[]>("toggle_clipboard_pin", { id });
}

export async function deleteClipboardItem(id: number): Promise<ClipboardItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ClipboardItem[]>("delete_clipboard_item", { id });
}

export async function clearUnpinnedClipboard(): Promise<ClipboardItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ClipboardItem[]>("clear_unpinned_clipboard");
}

export async function stripClipboardPlainText(): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>("strip_clipboard_plain_text");
}

export async function transformTextTool(
  input: string,
  kind: TextTransformKind
): Promise<string> {
  if (!isTauriRuntime()) return input.toUpperCase();
  return invoke<string>("transform_text_tool", { input, kind });
}

export async function analyzeTextTool(input: string): Promise<TextStats> {
  if (!isTauriRuntime()) {
    return {
      chars: input.length,
      words: input.trim() ? input.trim().split(/\s+/).length : 0,
      lines: input ? input.split(/\r?\n/).length : 0,
      bytes: new TextEncoder().encode(input).length,
    };
  }
  return invoke<TextStats>("analyze_text_tool", { input });
}

export async function pickAndPinApp(): Promise<PinnedApp[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PinnedApp[]>("pick_and_pin_app");
}

export async function launchPinnedApp(id: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("launch_pinned_app", { id });
}

export async function removePinnedApp(id: number): Promise<PinnedApp[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PinnedApp[]>("remove_pinned_app", { id });
}

export async function reorderPinnedApps(orderedIds: number[]): Promise<PinnedApp[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PinnedApp[]>("reorder_pinned_apps", { orderedIds });
}

// Phase 4: Drag-and-Drop File Shelf
export async function pickAndAddShelfFiles(): Promise<ShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ShelfItem[]>("pick_and_add_shelf_files");
}

export async function removeShelfItem(id: number): Promise<ShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ShelfItem[]>("remove_shelf_item", { id });
}

export async function clearShelfItems(): Promise<ShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ShelfItem[]>("clear_shelf_items");
}

export async function revealShelfItem(id: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("reveal_shelf_item", { id });
}

export async function startShelfDrag(id: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("start_shelf_drag", { id });
}

// Phase 5: Notes, Pomodoro Timer & Natural-Language Reminders
export async function createNoteFolder(name: string): Promise<NoteFolder[]> {
  if (!isTauriRuntime()) return [];
  return invoke<NoteFolder[]>("create_note_folder", { name });
}

export async function deleteNoteFolder(id: number): Promise<NoteFolder[]> {
  if (!isTauriRuntime()) return [];
  return invoke<NoteFolder[]>("delete_note_folder", { id });
}

export async function loadFolderNote(folderId: number): Promise<NoteItem> {
  if (!isTauriRuntime()) {
    return { id: folderId, folderId, title: "", content: "", updatedAt: Date.now() };
  }
  return invoke<NoteItem>("load_folder_note", { folderId });
}

export async function saveNote(id: number, title: string, content: string): Promise<NoteItem> {
  if (!isTauriRuntime()) {
    return { id, folderId: 1, title, content, updatedAt: Date.now() };
  }
  return invoke<NoteItem>("save_note", { id, title, content });
}

export async function timerStart(): Promise<TimerSnapshot> {
  if (!isTauriRuntime()) {
    return {
      running: true,
      remainingSecs: 25 * 60,
      totalSecs: 25 * 60,
      endsAtMs: Date.now() + 25 * 60 * 1000,
    };
  }
  return invoke<TimerSnapshot>("timer_start");
}

export async function timerPause(): Promise<TimerSnapshot> {
  if (!isTauriRuntime()) {
    return { running: false, remainingSecs: 25 * 60, totalSecs: 25 * 60, endsAtMs: null };
  }
  return invoke<TimerSnapshot>("timer_pause");
}

export async function timerAddMinute(minutes: number): Promise<TimerSnapshot> {
  if (!isTauriRuntime()) {
    return { running: false, remainingSecs: 26 * 60, totalSecs: 26 * 60, endsAtMs: null };
  }
  return invoke<TimerSnapshot>("timer_add_minute", { minutes });
}

export async function timerReset(): Promise<TimerSnapshot> {
  if (!isTauriRuntime()) {
    return { running: false, remainingSecs: 25 * 60, totalSecs: 25 * 60, endsAtMs: null };
  }
  return invoke<TimerSnapshot>("timer_reset");
}

export async function timerSetPreset(minutes: number): Promise<TimerSnapshot> {
  if (!isTauriRuntime()) {
    return {
      running: false,
      remainingSecs: minutes * 60,
      totalSecs: minutes * 60,
      endsAtMs: null,
    };
  }
  return invoke<TimerSnapshot>("timer_set_preset", { minutes });
}

export function dismissTimerAlert(): void {
  if (!isTauriRuntime()) return;
  void invoke("dismiss_timer_alert");
}

export async function createNaturalReminder(input: string): Promise<ReminderItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ReminderItem[]>("create_natural_reminder", { input });
}

export async function toggleReminderDone(id: number, completed: boolean): Promise<ReminderItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ReminderItem[]>("toggle_reminder_done", { id, completed });
}

export async function snoozeReminder(id: number, minutes: number): Promise<ReminderItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ReminderItem[]>("snooze_reminder", { id, minutes });
}

export async function deleteReminder(id: number): Promise<ReminderItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ReminderItem[]>("delete_reminder", { id });
}

// Phase 6: Screen Capture Suite
export async function startCaptureTool(mode: CaptureMode): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("start_capture_tool", { mode });
}

export async function getCaptureSession(): Promise<CaptureSession> {
  return invoke<CaptureSession>("get_capture_session");
}

export async function getCaptureImage(): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("get_capture_image");
}

export async function cancelCaptureOverlay(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("cancel_capture_overlay");
}

export async function runOcrOnRegion(rect: CaptureRect): Promise<string> {
  return invoke<string>("run_ocr_on_region", { rect });
}

export async function scanQrOnRegion(rect: CaptureRect | null): Promise<QrScanResult> {
  return invoke<QrScanResult>("scan_qr_on_region", { rect });
}

export async function pickScreenColor(
  x: number,
  y: number,
  format: "hex" | "rgb" | "hsl"
): Promise<[string, ColorSwatch[]]> {
  return invoke<[string, ColorSwatch[]]>("pick_screen_color", { x, y, format });
}

export async function listColorSwatches(): Promise<ColorSwatch[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ColorSwatch[]>("list_color_swatches");
}

export async function copyAnnotatedPng(pngDataUrl: string): Promise<void> {
  return invoke("copy_annotated_png", { pngDataUrl });
}

export async function saveAnnotatedPng(pngDataUrl: string): Promise<string> {
  return invoke<string>("save_annotated_png", { pngDataUrl });
}

export async function sendAnnotatedPngToShelf(pngDataUrl: string): Promise<ShelfItem[]> {
  return invoke<ShelfItem[]>("send_annotated_png_to_shelf", { pngDataUrl });
}

export async function startScreenRecording(
  rect: CaptureRect | null,
  format: RecordingFormat
): Promise<RecordingStatus> {
  return invoke<RecordingStatus>("start_screen_recording", { rect, format });
}

export async function stopScreenRecording(): Promise<RecordingStatus> {
  if (!isTauriRuntime()) {
    return { active: false, elapsedSecs: 0, format: "MP4", outputPath: null };
  }
  return invoke<RecordingStatus>("stop_screen_recording");
}

// Phase 7: Quick Toggles, Weather, Command Bar & Local BYOK AI Chat
export async function getQuickToggles(): Promise<QuickTogglesState> {
  if (!isTauriRuntime()) {
    return {
      wifiAvailable: true,
      wifiEnabled: true,
      bluetoothAvailable: true,
      bluetoothEnabled: false,
      vpnName: null,
      windowsDarkMode: true,
      brightnessAvailable: true,
      brightnessPercent: 78,
      bluetoothDevices: [{ name: "WH-1000XM5", batteryPercent: 86 }],
    };
  }
  return invoke<QuickTogglesState>("get_quick_toggles");
}

export async function setQuickRadio(
  kind: "wifi" | "bluetooth",
  enabled: boolean
): Promise<QuickTogglesState> {
  return invoke<QuickTogglesState>("set_quick_radio", { kind, enabled });
}

export async function setWindowsDarkMode(dark: boolean): Promise<QuickTogglesState> {
  return invoke<QuickTogglesState>("set_windows_dark_mode", { dark });
}

export async function setDisplayBrightness(percent: number): Promise<number> {
  return invoke<number>("set_display_brightness", { percent: Math.round(percent) });
}

export async function openVpnSettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("open_vpn_settings");
}

export async function lockWorkstation(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("lock_workstation");
}

export async function sleepWorkstation(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("sleep_workstation");
}

let previewKeepAwakeActive = false;

export async function setKeepAwake(
  active: boolean,
  durationMins: number | null
): Promise<KeepAwakeSnapshot> {
  if (!isTauriRuntime()) {
    previewKeepAwakeActive = active;
    const endsAtMs = active && durationMins ? Date.now() + durationMins * 60_000 : null;
    return {
      active,
      durationMins: active ? durationMins : null,
      endsAtMs,
      remainingSecs: active && durationMins ? durationMins * 60 : null,
      autoApp: null,
    };
  }
  return invoke<KeepAwakeSnapshot>("set_keep_awake", { active, durationMins });
}

export async function toggleKeepAwake(
  durationMins: number | null = null
): Promise<KeepAwakeSnapshot> {
  if (!isTauriRuntime()) {
    const nextActive = durationMins === null ? !previewKeepAwakeActive : true;
    return setKeepAwake(nextActive, durationMins);
  }
  return invoke<KeepAwakeSnapshot>("toggle_keep_awake", { durationMins });
}

export async function searchWeatherLocations(query: string): Promise<WeatherLocation[]> {
  if (!isTauriRuntime()) return [];
  return invoke<WeatherLocation[]>("search_weather_locations", { query });
}

export async function getCachedWeather(): Promise<WeatherSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<WeatherSnapshot | null>("get_cached_weather");
}

export async function getWeatherForecast(forceRefresh = false): Promise<WeatherSnapshot> {
  return invoke<WeatherSnapshot>("get_weather_forecast", { forceRefresh });
}

export async function setWeatherLocation(location: WeatherLocation): Promise<WeatherSnapshot> {
  return invoke<WeatherSnapshot>("set_weather_location", { location });
}

export async function searchCommandApps(query: string): Promise<CommandAppEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CommandAppEntry[]>("search_command_apps", { query });
}

export async function launchCommandApp(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("launch_command_app", { path });
}

export async function evalCommandCalc(input: string): Promise<CalcResult | null> {
  if (!isTauriRuntime()) return null;
  return invoke<CalcResult | null>("eval_command_calc", { input });
}

export async function copyPlainText(text: string): Promise<void> {
  if (!isTauriRuntime()) {
    await navigator.clipboard?.writeText(text).catch(() => {});
    return;
  }
  return invoke("copy_plain_text", { text });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("open_external_url", { url });
}

export async function getAiConfig(): Promise<AiProviderConfig> {
  if (!isTauriRuntime()) {
    return {
      baseUrl: "http://localhost:11434/v1",
      model: "llama3.2",
      systemPrompt: "You are a concise, helpful desktop assistant.",
      hasApiKey: false,
    };
  }
  return invoke<AiProviderConfig>("get_ai_config");
}

export async function saveAiConfig(params: {
  baseUrl: string;
  model: string;
  systemPrompt: string;
  newApiKey: string | null;
  clearApiKey: boolean;
}): Promise<AiProviderConfig> {
  return invoke<AiProviderConfig>("save_ai_config", params);
}

export async function listAiThreads(): Promise<AiThread[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AiThread[]>("list_ai_threads");
}

export async function createAiThread(title: string): Promise<AiThread> {
  return invoke<AiThread>("create_ai_thread", { title });
}

export async function deleteAiThread(id: number): Promise<AiThread[]> {
  return invoke<AiThread[]>("delete_ai_thread", { id });
}

export async function listAiMessages(threadId: number): Promise<AiMessage[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AiMessage[]>("list_ai_messages", { threadId });
}

export async function sendAiMessage(threadId: number, prompt: string): Promise<AiMessage> {
  return invoke<AiMessage>("send_ai_message", { threadId, prompt });
}

export async function cancelAiStream(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("cancel_ai_stream");
}

export async function testAiConnection(params: {
  baseUrl: string;
  model: string;
  overrideApiKey: string | null;
}): Promise<string> {
  return invoke<string>("test_ai_connection", params);
}

export async function checkForUpdates(): Promise<UpdateInfo> {
  if (!isTauriRuntime()) {
    return {
      currentVersion: "1.6.0",
      latestVersion: "1.6.0",
      updateAvailable: false,
      installKind: "portable",
      releaseUrl: "https://github.com/thimira20011/windows-dynamic-island/releases",
      assetName: null,
      downloadUrl: null,
      sha256Url: null,
      isInstaller: false,
      notesSummary: "",
      publishedAt: "",
    };
  }
  return invoke<UpdateInfo>("check_for_updates");
}

export async function installAppUpdate(params: {
  downloadUrl: string;
  assetName: string;
  sha256Url: string | null;
  isInstaller: boolean;
}): Promise<void> {
  return invoke("install_app_update", params);
}

export async function exportProfileBackup(): Promise<string | null> {
  if (!isTauriRuntime()) return "windows-dynamic-island-backup.json";
  return invoke<string | null>("export_profile_backup");
}

export async function importProfileBackup(): Promise<ImportBackupResult | null> {
  if (!isTauriRuntime()) return null;
  return invoke<ImportBackupResult | null>("import_profile_backup");
}

export async function getMonitors(): Promise<MonitorDescriptor[]> {
  if (!isTauriRuntime()) return browserPreviewBootstrap().monitors;
  return invoke<MonitorDescriptor[]>("get_monitors");
}

export function quitApp(): void {
  if (!isTauriRuntime()) return;
  void invoke("quit_app");
}

export interface IslandEventHandlers {
  onHoverChange: (hovered: boolean) => void;
  onTabDodgeChange: (dodged: boolean) => void;
  onVolumeHud: (hud: VolumeHudEvent) => void;
  onStatusHud: (hud: StatusHudEvent) => void;
  onQuickHotkey: (action: "area" | "ocr" | "clipboard") => void;
  onMediaUpdate: (media: MediaSnapshot) => void;
  onAudioUpdate: (audio: AudioState) => void;
  onActivityUpdate: (activity: Activity) => void;
  onTelemetryUpdate: (telemetry: SystemTelemetry) => void;
  onClipboardUpdate: (item: ClipboardItem) => void;
  onSettingsUpdate: (settings: IslandSettings) => void;
  onTrayAction: (action: "togglePin" | "openSettings" | "checkUpdates") => void;
  onMediaNotice: (message: string) => void;
  onShelfUpdate: (items: ShelfItem[]) => void;
  onShelfDragHover: (active: boolean) => void;
  onTimerUpdate: (timer: TimerSnapshot) => void;
  onKeepAwakeUpdate: (keepAwake: KeepAwakeSnapshot) => void;
  onTimerAlert: (label: string) => void;
  onReminderDue: (reminder: ReminderItem) => void;
  onCaptureNotice: (message: string) => void;
  onQrResult: (result: QrScanResult) => void;
  onRecordingUpdate: (status: RecordingStatus) => void;
  onOpenCommandBar: () => void;
  onAiStream: (event: AiStreamEvent) => void;
  onAudioPeak: (peak: number) => void;
  onUpdateProgress: (percent: number) => void;
  onFullscreenHidden: (hidden: boolean) => void;
  onSystemTheme: (dark: boolean) => void;
}

export async function subscribeIslandEvents(
  handlers: IslandEventHandlers
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }

  const unlisteners = await Promise.all([
    listen<boolean>("island://cursor-hover", (e) => handlers.onHoverChange(e.payload)),
    listen<boolean>("island://tab-dodge", (e) => handlers.onTabDodgeChange(e.payload)),
    listen<VolumeHudEvent>("island://volume-hud", (e) => handlers.onVolumeHud(e.payload)),
    listen<StatusHudEvent>("island://status-hud", (e) => handlers.onStatusHud(e.payload)),
    listen<"area" | "ocr" | "clipboard">("island://quick-hotkey", (e) =>
      handlers.onQuickHotkey(e.payload)
    ),
    listen<MediaSnapshot>("island://media-update", (e) => handlers.onMediaUpdate(e.payload)),
    listen<AudioState>("island://audio-update", (e) => handlers.onAudioUpdate(e.payload)),
    listen<Activity>("island://activity-update", (e) => handlers.onActivityUpdate(e.payload)),
    listen<SystemTelemetry>("island://telemetry-update", (e) =>
      handlers.onTelemetryUpdate(e.payload)
    ),
    listen<ClipboardItem>("island://clipboard-update", (e) =>
      handlers.onClipboardUpdate(e.payload)
    ),
    listen<IslandSettings>("island://settings-update", (e) =>
      handlers.onSettingsUpdate(e.payload)
    ),
    listen<"togglePin" | "openSettings" | "checkUpdates">("island://tray-action", (e) =>
      handlers.onTrayAction(e.payload)
    ),
    listen<string>("island://media-notice", (e) => handlers.onMediaNotice(e.payload)),
    listen<ShelfItem[]>("island://shelf-update", (e) => handlers.onShelfUpdate(e.payload)),
    listen<boolean>("island://shelf-drag-hover", (e) => handlers.onShelfDragHover(e.payload)),
    listen<TimerSnapshot>("island://timer-update", (e) => handlers.onTimerUpdate(e.payload)),
    listen<KeepAwakeSnapshot>("island://keep-awake-update", (e) =>
      handlers.onKeepAwakeUpdate(e.payload)
    ),
    listen<string>("island://timer-alert", (e) => handlers.onTimerAlert(e.payload)),
    listen<ReminderItem>("island://reminder-due", (e) => handlers.onReminderDue(e.payload)),
    listen<string>("island://capture-notice", (e) => handlers.onCaptureNotice(e.payload)),
    listen<QrScanResult>("island://qr-result", (e) => handlers.onQrResult(e.payload)),
    listen<RecordingStatus>("island://recording-update", (e) =>
      handlers.onRecordingUpdate(e.payload)
    ),
    listen<void>("island://open-command-bar", () => handlers.onOpenCommandBar()),
    listen<AiStreamEvent>("island://ai-stream", (e) => handlers.onAiStream(e.payload)),
    listen<number>("island://audio-peak", (e) => handlers.onAudioPeak(e.payload)),
    listen<number>("island://update-progress", (e) => handlers.onUpdateProgress(e.payload)),
    listen<boolean>("island://fullscreen-hidden", (e) => handlers.onFullscreenHidden(e.payload)),
    listen<boolean>("island://system-theme", (e) => handlers.onSystemTheme(e.payload)),
  ]);

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
