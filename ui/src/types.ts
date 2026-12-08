export type ThemeMode = "dark" | "light";
export type SurfaceMaterial = "oledBlack" | "liquidGlassDark" | "frostedLight";
export type OledIdleBehavior = "off" | "dim" | "stealthCollapse";
export type CharacterStyle = "none" | "cat";
export type TabId =
  | "home"
  | "clipboard"
  | "shelf"
  | "textTools"
  | "aiChat"
  | "note"
  | "weather"
  | "toggles"
  | "settings";

export type PlaybackStatus = "playing" | "paused" | "stopped" | "none";

export type MediaCommand =
  | { action: "togglePlayPause" }
  | { action: "next" }
  | { action: "previous" }
  | { action: "seek"; positionSecs: number };

export interface OledCareSettings {
  enabled: boolean;
  pixelShift: boolean;
  idleBehavior: OledIdleBehavior;
  idleTimeoutSecs: number;
}

export interface IslandSettings {
  theme: ThemeMode;
  surface: SurfaceMaterial;
  glassOpacity: number;
  oledCare: OledCareSettings;
  scale: number;
  autoHideFullscreen: boolean;
  character: CharacterStyle;
  preferredMonitor: string | null;
  launchAtLogin: boolean;
  liquidWaveEnabled: boolean;
  syncedLyricsEnabled: boolean;
  showNetworkSpeed: boolean;
}

export interface MediaSnapshot {
  title: string;
  artist: string;
  album: string;
  sourceApp: string;
  status: PlaybackStatus;
  canPlayPause: boolean;
  canNext: boolean;
  canPrevious: boolean;
  canSeek: boolean;
  positionSecs: number;
  durationSecs: number;
  sampledAtMs: number;
  artworkDataUrl: string | null;
  accentHex: string | null;
}

export interface LyricLine {
  timeSecs: number;
  text: string;
}

export interface AudioDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AudioState {
  volumePercent: number;
  muted: boolean;
  defaultDeviceId: string | null;
  defaultDeviceName: string;
  devices: AudioDevice[];
}

export type PrivacySource = "microphone" | "camera" | "both";

export type Activity =
  | { kind: "screenRecording"; elapsedSecs: number; format: string }
  | { kind: "timerAlert"; label: string }
  | {
      kind: "agentAttention";
      agentName: string;
      summary: string;
      waitingApproval: boolean;
    }
  | {
      kind: "download";
      fileName: string;
      sizeLabel: string;
      speedMbps: number;
      progress: number | null;
    }
  | { kind: "timerRunning"; remainingSecs: number; totalSecs: number }
  | {
      kind: "media";
      title: string;
      artist: string;
      isPlaying: boolean;
      accentHex: string | null;
    }
  | { kind: "privacy"; source: PrivacySource; appName: string }
  | { kind: "vpn"; name: string; connected: boolean }
  | { kind: "shelf"; count: number }
  | { kind: "idle" };

export interface ClipboardItem {
  id: number;
  kind: string;
  contentText: string;
  pinned: boolean;
  createdAt: number;
}

export interface PinnedApp {
  id: number;
  name: string;
  targetPath: string;
  iconDataUrl: string | null;
}

export interface ShelfItem {
  id: number;
  filePath: string;
  displayName: string;
  sizeBytes: number;
  isDir: boolean;
  extension: string;
  addedAt: number;
}

export interface NoteFolder {
  id: number;
  name: string;
  sortOrder: number;
}

export interface NoteItem {
  id: number;
  folderId: number;
  title: string;
  content: string;
  updatedAt: number;
}

export interface ReminderItem {
  id: number;
  title: string;
  dueAt: number;
  completed: boolean;
  createdAt: number;
}

export interface TimerSnapshot {
  running: boolean;
  remainingSecs: number;
  totalSecs: number;
  endsAtMs: number | null;
}

export type TextTransformKind =
  | "upper"
  | "lower"
  | "title"
  | "camelCase"
  | "snakeCase"
  | "kebabCase"
  | "trimClean"
  | "sortDedupLines"
  | "jsonPretty"
  | "jsonMinify"
  | "urlEncode"
  | "urlDecode"
  | "base64Encode"
  | "base64Decode"
  | "sha256Hex";

export interface TextStats {
  chars: number;
  words: number;
  lines: number;
  bytes: number;
}

export interface SystemTelemetry {
  cpuPercent: number;
  ramUsedGb: number;
  ramTotalGb: number;
  ramPercent: number;
  batteryPercent: number | null;
  isCharging: boolean;
  netDownBps: number;
  netUpBps: number;
  timeShort: string;
  timeFull: string;
  dateLabel: string;
}

export interface MonitorDescriptor {
  id: string;
  name: string;
  width: number;
  height: number;
  isPrimary: boolean;
}

export interface HitRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BootstrapPayload {
  settings: IslandSettings;
  media: MediaSnapshot;
  audio: AudioState;
  activity: Activity;
  telemetry: SystemTelemetry;
  clipboard: ClipboardItem[];
  pinnedApps: PinnedApp[];
  shelfItems: ShelfItem[];
  noteFolders: NoteFolder[];
  activeNote: NoteItem | null;
  reminders: ReminderItem[];
  timer: TimerSnapshot;
  monitors: MonitorDescriptor[];
}

export const DEFAULT_SETTINGS: IslandSettings = {
  theme: "dark",
  surface: "oledBlack",
  glassOpacity: 0.74,
  oledCare: {
    enabled: true,
    pixelShift: true,
    idleBehavior: "dim",
    idleTimeoutSecs: 30,
  },
  scale: 1.0,
  autoHideFullscreen: true,
  character: "none",
  preferredMonitor: null,
  launchAtLogin: false,
  liquidWaveEnabled: true,
  syncedLyricsEnabled: true,
  showNetworkSpeed: true,
};
