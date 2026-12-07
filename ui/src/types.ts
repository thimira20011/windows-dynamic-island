export type ThemeMode = "dark" | "light";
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
export type MediaCommand = "togglePlayPause" | "next" | "previous";

export interface IslandSettings {
  theme: ThemeMode;
  scale: number;
  autoHideFullscreen: boolean;
  character: CharacterStyle;
  preferredMonitor: string | null;
  launchAtLogin: boolean;
  liquidWaveEnabled: boolean;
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
  artworkDataUrl: string | null;
  accentHex: string | null;
}

export interface SystemTelemetry {
  cpuPercent: number;
  ramUsedGb: number;
  ramTotalGb: number;
  ramPercent: number;
  batteryPercent: number | null;
  isCharging: boolean;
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
  telemetry: SystemTelemetry;
  monitors: MonitorDescriptor[];
}

export const DEFAULT_SETTINGS: IslandSettings = {
  theme: "dark",
  scale: 1.0,
  autoHideFullscreen: true,
  character: "none",
  preferredMonitor: null,
  launchAtLogin: false,
  liquidWaveEnabled: true,
};
