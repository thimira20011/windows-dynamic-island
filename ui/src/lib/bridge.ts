import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  DEFAULT_SETTINGS,
  type Activity,
  type AudioState,
  type BootstrapPayload,
  type ClipboardItem,
  type HitRect,
  type IslandSettings,
  type LyricLine,
  type MediaCommand,
  type MediaSnapshot,
  type MonitorDescriptor,
  type NoteFolder,
  type NoteItem,
  type PinnedApp,
  type ReminderItem,
  type ShelfItem,
  type SystemTelemetry,
  type TextStats,
  type TextTransformKind,
  type TimerSnapshot,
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
    monitors: [
      {
        id: "DISPLAY1",
        name: "DISPLAY1 (Primary)",
        width: 2560,
        height: 1440,
        isPrimary: true,
      },
    ],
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

export function sendMediaCommand(command: MediaCommand): void {
  if (!isTauriRuntime()) return;
  void invoke("send_media_command", { command });
}

export function setAudioVolume(percent: number): void {
  if (!isTauriRuntime()) return;
  void invoke("set_audio_volume", { percent: Math.round(percent) });
}

export function toggleAudioMute(): void {
  if (!isTauriRuntime()) return;
  void invoke("toggle_audio_mute");
}

export function setAudioDevice(deviceId: string): void {
  if (!isTauriRuntime()) return;
  void invoke("set_audio_device", { deviceId });
}

export function refreshAudio(): void {
  if (!isTauriRuntime()) return;
  void invoke("refresh_audio");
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

export async function pasteClipboardItem(text: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("paste_clipboard_item", { text });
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
  onMediaUpdate: (media: MediaSnapshot) => void;
  onAudioUpdate: (audio: AudioState) => void;
  onActivityUpdate: (activity: Activity) => void;
  onTelemetryUpdate: (telemetry: SystemTelemetry) => void;
  onClipboardUpdate: (item: ClipboardItem) => void;
  onSettingsUpdate: (settings: IslandSettings) => void;
  onTrayAction: (action: "togglePin" | "openSettings") => void;
  onMediaNotice: (message: string) => void;
  onShelfUpdate: (items: ShelfItem[]) => void;
  onShelfDragHover: (active: boolean) => void;
  onTimerUpdate: (timer: TimerSnapshot) => void;
  onTimerAlert: (label: string) => void;
  onReminderDue: (reminder: ReminderItem) => void;
}

export async function subscribeIslandEvents(
  handlers: IslandEventHandlers
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }

  const unlisteners = await Promise.all([
    listen<boolean>("island://cursor-hover", (e) => handlers.onHoverChange(e.payload)),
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
    listen<"togglePin" | "openSettings">("island://tray-action", (e) =>
      handlers.onTrayAction(e.payload)
    ),
    listen<string>("island://media-notice", (e) => handlers.onMediaNotice(e.payload)),
    listen<ShelfItem[]>("island://shelf-update", (e) => handlers.onShelfUpdate(e.payload)),
    listen<boolean>("island://shelf-drag-hover", (e) => handlers.onShelfDragHover(e.payload)),
    listen<TimerSnapshot>("island://timer-update", (e) => handlers.onTimerUpdate(e.payload)),
    listen<string>("island://timer-alert", (e) => handlers.onTimerAlert(e.payload)),
    listen<ReminderItem>("island://reminder-due", (e) => handlers.onReminderDue(e.payload)),
  ]);

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
