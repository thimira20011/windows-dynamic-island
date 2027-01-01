export type ThemeMode = "dark" | "light";
export type SurfaceMaterial = "oledBlack" | "liquidGlassDark" | "frostedLight";
export type IslandShape = "notch" | "floatingPill" | "flushCapsule" | "chamfer" | "squircle";
export type IslandAnchor = "left" | "center" | "right";
export type HomeTileId =
  | "area"
  | "fullscreen"
  | "ocr"
  | "qr"
  | "color"
  | "plain"
  | "record"
  | "command"
  | "micMute"
  | "lockPc"
  | "sleepPc"
  | "darkMode"
  | "stopwatch"
  | "keepAwake"
  | "switchAudio"
  | "settings";

export interface ToolHotkeys {
  area: string;
  ocr: string;
  micMute: string;
  clipboard: string;
  switchAudio: string;
}

export interface KeepAwakeSnapshot {
  active: boolean;
  durationMins: number | null;
  endsAtMs: number | null;
  remainingSecs: number | null;
  autoApp: string | null;
}

export interface ImportBackupResult {
  settings: IslandSettings;
  pinnedApps: PinnedApp[];
}

export interface StopwatchState {
  running: boolean;
  startedAtMs: number | null;
  accumulatedMs: number;
  laps: number[];
}

export const DEFAULT_HOME_TILES: readonly HomeTileId[] = [
  "area",
  "fullscreen",
  "ocr",
  "qr",
  "color",
  "plain",
  "record",
  "command",
];

export const DEFAULT_TOOL_HOTKEYS: ToolHotkeys = {
  area: "alt+shift+s",
  ocr: "alt+shift+o",
  micMute: "alt+shift+m",
  clipboard: "alt+shift+v",
  switchAudio: "alt+shift+a",
};
export type OledIdleBehavior = "off" | "dim" | "stealthCollapse";
export type TabBarProtection = "smartDodge" | "reserveTopSpace" | "autoTuckBrowsers" | "off";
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
  followActiveMonitor: boolean;
  launchAtLogin: boolean;
  liquidWaveEnabled: boolean;
  syncedLyricsEnabled: boolean;
  showNetworkSpeed: boolean;
  commandShortcut: string;
  followSystemTheme: boolean;
  autoCheckUpdates: boolean;
  tabBarProtection: TabBarProtection;
  use24HourClock: boolean;
  useFahrenheit: boolean;
  quickToolHotkeys: boolean;
  statusHudEnabled: boolean;
  shape: IslandShape;
  anchor: IslandAnchor;
  accentColor: string | null;
  homeTiles: HomeTileId[];
  clipboardRetentionHours: number | null;
  toolHotkeys: ToolHotkeys;
  autoKeepAwakeApps: boolean;
  calendarIcsUrl: string | null;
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
  micMuted: boolean;
  hasMic: boolean;
  defaultDeviceId: string | null;
  defaultDeviceName: string;
  devices: AudioDevice[];
}

export interface VolumeHudEvent {
  volumePercent: number;
  muted: boolean;
}

export interface AppAudioSession {
  pid: number;
  name: string;
  volumePercent: number;
  muted: boolean;
  active: boolean;
}

export interface BluetoothBatteryDevice {
  name: string;
  batteryPercent: number;
}

export interface StatusHudEvent {
  kind:
    | "capsLock"
    | "micMute"
    | "bluetooth"
    | "keyboard"
    | "power"
    | "audio"
    | "awake"
    | "usb"
    | string;
  label: string;
  detail: string;
  active: boolean;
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
      kind: "meeting";
      title: string;
      startsInMins: number;
      inProgress: boolean;
      joinUrl: string | null;
    }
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
  imageDataUrl?: string | null;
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

export type CaptureMode =
  | "area"
  | "fullscreen"
  | "ocr"
  | "qr"
  | "color"
  | "recordRegion";

export type RecordingFormat = "mp4" | "gif";

export interface CaptureRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ColorSwatch {
  id: number;
  hex: string;
  rgb: string;
  hsl: string;
  createdAt: number;
}

export interface CaptureSession {
  mode: CaptureMode;
  width: number;
  height: number;
  monitorLeft: number;
  monitorTop: number;
  dpiScale: number;
  imageDataUrl: string;
  recentSwatches: ColorSwatch[];
}

export interface QrScanResult {
  payload: string;
  isUrl: boolean;
}

export interface RecordingStatus {
  active: boolean;
  elapsedSecs: number;
  format: string;
  outputPath: string | null;
}

export interface QuickTogglesState {
  wifiAvailable: boolean;
  wifiEnabled: boolean;
  bluetoothAvailable: boolean;
  bluetoothEnabled: boolean;
  vpnName: string | null;
  windowsDarkMode: boolean;
  brightnessAvailable: boolean;
  brightnessPercent: number;
  bluetoothDevices: BluetoothBatteryDevice[];
}

export interface WeatherLocation {
  name: string;
  region: string;
  country: string;
  latitude: number;
  longitude: number;
}

export interface WeatherHourly {
  timeLabel: string;
  tempC: number;
  icon: string;
  precipProb: number;
}

export interface WeatherDaily {
  dayLabel: string;
  minC: number;
  maxC: number;
  icon: string;
  precipProb: number;
}

export interface WeatherSnapshot {
  location: WeatherLocation;
  tempC: number;
  feelsLikeC: number;
  humidity: number;
  windKmh: number;
  conditionLabel: string;
  icon: string;
  isDay: boolean;
  hourly: WeatherHourly[];
  daily: WeatherDaily[];
  fetchedAt: number;
}

export interface CommandAppEntry {
  name: string;
  path: string;
}

export interface CalcResult {
  input: string;
  formatted: string;
  kind: "math" | "unit";
}

export interface AiProviderConfig {
  baseUrl: string;
  model: string;
  systemPrompt: string;
  hasApiKey: boolean;
}

export interface AiThread {
  id: number;
  title: string;
  model: string;
  updatedAt: number;
}

export interface AiMessage {
  id: number;
  threadId: number;
  role: "user" | "assistant" | "system";
  content: string;
  createdAt: number;
}

export interface AiStreamEvent {
  threadId: number;
  delta: string;
  done: boolean;
  error: string | null;
}

export type InstallKind = "machineMsi" | "userNsis" | "portable";

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  installKind: InstallKind;
  releaseUrl: string;
  assetName: string | null;
  downloadUrl: string | null;
  sha256Url: string | null;
  isInstaller: boolean;
  notesSummary: string;
  publishedAt: string;
}

export interface BootstrapPayload {
  settings: IslandSettings;
  media: MediaSnapshot;
  audio: AudioState;
  activity: Activity;
  telemetry: SystemTelemetry;
  clipboard: ClipboardItem[];
  clipboardCount: number;
  pinnedApps: PinnedApp[];
  shelfItems: ShelfItem[];
  noteFolders: NoteFolder[];
  activeNote: NoteItem | null;
  reminders: ReminderItem[];
  timer: TimerSnapshot;
  keepAwake: KeepAwakeSnapshot;
  recording: RecordingStatus;
  monitors: MonitorDescriptor[];
  windowsDarkMode: boolean;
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
  followActiveMonitor: false,
  launchAtLogin: false,
  liquidWaveEnabled: true,
  syncedLyricsEnabled: true,
  showNetworkSpeed: true,
  commandShortcut: "alt+space",
  followSystemTheme: false,
  autoCheckUpdates: true,
  tabBarProtection: "smartDodge",
  use24HourClock: true,
  useFahrenheit: false,
  quickToolHotkeys: true,
  statusHudEnabled: true,
  shape: "notch",
  anchor: "center",
  accentColor: null,
  homeTiles: [...DEFAULT_HOME_TILES],
  clipboardRetentionHours: null,
  toolHotkeys: { ...DEFAULT_TOOL_HOTKEYS },
  autoKeepAwakeApps: false,
  calendarIcsUrl: null,
};
