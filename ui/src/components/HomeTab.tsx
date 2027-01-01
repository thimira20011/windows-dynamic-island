import {
  Activity as ActivityIcon,
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  Coffee,
  Crop,
  Disc3,
  Eraser,
  Headphones,
  Lock,
  Mic,
  MicOff,
  Monitor,
  Moon,
  MoonStar,
  Music2,
  Pause,
  Pencil,
  Pipette,
  Play,
  Plus,
  QrCode,
  RotateCcw,
  ScanText,
  Search,
  Settings,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Square,
  Sun,
  Timer,
  Video,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useState } from "react";
import {
  listAudioSessions,
  setAppSessionVolume,
  toggleAppSessionMute,
} from "../lib/bridge";
import {
  DEFAULT_HOME_TILES,
  type AppAudioSession,
  type AudioState,
  type HomeTileId,
  type KeepAwakeSnapshot,
  type MediaCommand,
  type MediaSnapshot,
  type PinnedApp,
  type SystemTelemetry,
} from "../types";
import { FluidSlider } from "./FluidSlider";
import { NetworkSparkline } from "./NetworkSparkline";
import { WavyMediaProgress } from "./WavyMediaProgress";

interface HomeTabProps {
  media: MediaSnapshot;
  audio: AudioState;
  telemetry: SystemTelemetry;
  netDownHistory: readonly number[];
  netUpHistory: readonly number[];
  pinnedApps: PinnedApp[];
  homeTiles: readonly HomeTileId[];
  isWindowsDark: boolean;
  stopwatchRunning: boolean;
  keepAwake: KeepAwakeSnapshot;
  accentHex: string;
  livePositionSecs: number;
  activeLyric: string | null;
  showNetworkSpeed: boolean;
  isRecording: boolean;
  onMediaCommand: (cmd: MediaCommand) => void;
  onSetVolume: (pct: number) => void;
  onToggleMute: () => void;
  onToggleMicMute: () => void;
  onSelectAudioDevice: (id: string) => void;
  onQuickAction: (actionId: QuickActionId) => void;
  onUpdateHomeTiles: (nextTiles: HomeTileId[]) => void;
  onPinApp: () => void;
  onLaunchApp: (id: number) => void;
  onRemoveApp: (id: number) => void;
  onReorderApps: (orderedIds: number[]) => void;
}

export type QuickActionId = HomeTileId;

interface TileMeta {
  id: HomeTileId;
  label: string;
  Icon: typeof Crop;
  tint: string;
}

const ALL_HOME_TILES: ReadonlyArray<TileMeta> = [
  { id: "area", label: "Area", Icon: Crop, tint: "var(--island-accent-sky)" },
  { id: "fullscreen", label: "Full screen", Icon: Monitor, tint: "var(--island-accent-indigo)" },
  { id: "ocr", label: "Screen text", Icon: ScanText, tint: "var(--island-accent-violet)" },
  { id: "qr", label: "QR code", Icon: QrCode, tint: "var(--island-accent-emerald)" },
  { id: "color", label: "Color picker", Icon: Pipette, tint: "var(--island-accent-pink)" },
  { id: "plain", label: "Plain text", Icon: Eraser, tint: "var(--island-accent-amber)" },
  { id: "record", label: "Record screen", Icon: Video, tint: "var(--island-accent-rose)" },
  { id: "command", label: "Command", Icon: Search, tint: "var(--island-accent-cyan)" },
  { id: "micMute", label: "Mic mute", Icon: MicOff, tint: "var(--island-accent-rose)" },
  { id: "lockPc", label: "Lock PC", Icon: Lock, tint: "var(--island-accent-amber)" },
  { id: "sleepPc", label: "Sleep", Icon: MoonStar, tint: "var(--island-accent-indigo)" },
  { id: "darkMode", label: "Dark mode", Icon: Moon, tint: "var(--island-accent-violet)" },
  { id: "stopwatch", label: "Stopwatch", Icon: Timer, tint: "var(--island-accent-cyan)" },
  { id: "keepAwake", label: "Keep awake", Icon: Coffee, tint: "var(--island-accent-amber)" },
  { id: "switchAudio", label: "Switch audio", Icon: Headphones, tint: "var(--island-accent-sky)" },
  { id: "settings", label: "Settings", Icon: Settings, tint: "var(--island-accent-emerald)" },
];

const TILE_MAP: Record<HomeTileId, TileMeta> = ALL_HOME_TILES.reduce(
  (acc, item) => {
    acc[item.id] = item;
    return acc;
  },
  {} as Record<HomeTileId, TileMeta>
);

function formatClock(secs: number): string {
  const safe = Math.max(0, Math.floor(secs));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

function formatNetSpeed(bps: number): string {
  if (bps >= 1024 * 1024 * 1024) return `${(bps / (1024 * 1024 * 1024)).toFixed(1)} GB/s`;
  if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(1)} MB/s`;
  if (bps >= 1024) return `${Math.round(bps / 1024)} KB/s`;
  return bps > 0 ? `${bps} B/s` : "0 KB/s";
}

function formatCompactRate(bps: number): string {
  if (bps >= 1024 * 1024 * 1024) return `${(bps / (1024 * 1024 * 1024)).toFixed(1)}G`;
  if (bps >= 10 * 1024 * 1024) return `${Math.round(bps / (1024 * 1024))}M`;
  if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(1)}M`;
  if (bps >= 1024) return `${Math.round(bps / 1024)}K`;
  return bps > 0 ? `${bps}B` : "0K";
}

export function HomeTab({
  media,
  audio,
  telemetry,
  netDownHistory,
  netUpHistory,
  pinnedApps,
  homeTiles,
  isWindowsDark,
  stopwatchRunning,
  keepAwake,
  accentHex,
  livePositionSecs,
  activeLyric,
  showNetworkSpeed,
  isRecording,
  onMediaCommand,
  onSetVolume,
  onToggleMute,
  onToggleMicMute,
  onSelectAudioDevice,
  onQuickAction,
  onUpdateHomeTiles,
  onPinApp,
  onLaunchApp,
  onRemoveApp,
  onReorderApps,
}: HomeTabProps) {
  const [deviceMenuOpen, setDeviceMenuOpen] = useState(false);
  const [mixerOpen, setMixerOpen] = useState(false);
  const [appSessions, setAppSessions] = useState<AppAudioSession[]>([]);
  const [loadingMixer, setLoadingMixer] = useState(false);
  const [peekTelemetry, setPeekTelemetry] = useState(false);
  const [editingSlot, setEditingSlot] = useState<number | null>(null);
  const [dragAppId, setDragAppId] = useState<number | null>(null);
  const [dropAppId, setDropAppId] = useState<number | null>(null);

  const visibleTiles: HomeTileId[] =
    homeTiles.length === 8 ? [...homeTiles] : [...DEFAULT_HOME_TILES];

  const assignTileAtSlot = (slotIdx: number, nextTile: HomeTileId) => {
    const updated = [...visibleTiles];
    const existingIdx = updated.indexOf(nextTile);
    if (existingIdx !== -1 && existingIdx !== slotIdx) {
      // Swap cleanly when choosing a tile already present in another slot.
      updated[existingIdx] = updated[slotIdx];
    }
    updated[slotIdx] = nextTile;
    onUpdateHomeTiles(updated);
    setEditingSlot(null);
  };

  const handleDockDrop = (targetAppId: number) => {
    if (dragAppId === null || dragAppId === targetAppId) {
      setDragAppId(null);
      setDropAppId(null);
      return;
    }
    const ids = pinnedApps.map((a) => a.id);
    const fromIdx = ids.indexOf(dragAppId);
    const toIdx = ids.indexOf(targetAppId);
    if (fromIdx !== -1 && toIdx !== -1) {
      const [moved] = ids.splice(fromIdx, 1);
      ids.splice(toIdx, 0, moved);
      onReorderApps(ids);
    }
    setDragAppId(null);
    setDropAppId(null);
  };

  const toggleMixer = () => {
    setDeviceMenuOpen(false);
    setMixerOpen((wasOpen) => {
      const next = !wasOpen;
      if (next) {
        setLoadingMixer(true);
        void listAudioSessions()
          .then((list) => setAppSessions(list))
          .finally(() => setLoadingMixer(false));
      }
      return next;
    });
  };

  const isPlaying = media.status === "playing";
  const hasSession =
    (media.status === "playing" || media.status === "paused") &&
    (media.title.length > 0 || media.artist.length > 0);
  const showMediaCard = hasSession && !peekTelemetry;
  const netActive = telemetry.netDownBps + telemetry.netUpBps >= 1024;
  const peakDownBps = netDownHistory.reduce((acc, v) => (v > acc ? v : acc), 0);

  const duration = media.durationSecs > 0 ? media.durationSecs : 0;
  const clampedPos = duration > 0 ? Math.min(duration, Math.max(0, livePositionSecs)) : 0;

  return (
    <div className="tab-enter flex flex-col gap-2.5">
      <div className="grid min-w-0 grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)] gap-2.5">
        {/* Left column: Rich Media / Telemetry Card + Custom Hardware WASAPI Bar */}
        <div className="flex min-w-0 flex-col gap-2.5">
          {showMediaCard ? (
            <div
              className="relative flex min-w-0 flex-1 flex-col justify-between overflow-hidden rounded-[18px] p-3.5"
              style={{
                backgroundColor: "var(--island-surface)",
                backgroundImage: `radial-gradient(circle at 16% 24%, ${accentHex}30, transparent 62%)`,
                border: "1px solid var(--island-hairline)",
                boxShadow: "inset 0 1px 0 var(--island-inset-rim)",
              }}
            >
              <div className="flex min-w-0 items-center gap-3.5">
                {media.artworkDataUrl ? (
                  <img
                    src={media.artworkDataUrl}
                    alt={media.album || media.title}
                    className="h-[68px] w-[68px] shrink-0 rounded-[14px] object-cover"
                    style={{
                      border: "1px solid var(--island-hairline)",
                      boxShadow: `0 8px 22px -6px ${accentHex}66`,
                    }}
                  />
                ) : (
                  <div
                    className="flex h-[68px] w-[68px] shrink-0 items-center justify-center rounded-[14px] shadow-md"
                    style={{
                      background: `linear-gradient(135deg, ${accentHex}cc, #1e1630)`,
                    }}
                  >
                    <Disc3 className="h-7 w-7 text-white/90" strokeWidth={1.75} />
                  </div>
                )}

                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span
                      className="text-[10.5px] font-bold tracking-[0.09em] uppercase"
                      style={{ color: accentHex }}
                    >
                      {media.sourceApp || "MEDIA"}
                    </span>
                    {!isPlaying && (
                      <span
                        className="rounded px-1.5 py-[1px] text-[10.5px] font-semibold tracking-wide text-[var(--island-text-muted)] uppercase"
                        style={{ backgroundColor: "var(--island-surface-active)" }}
                      >
                        Paused
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 truncate text-[15.5px] font-bold tracking-[-0.02em] text-[var(--island-text-primary)]">
                    {media.title || "Unknown Track"}
                  </div>
                  <div className="truncate text-[12px] text-[var(--island-text-secondary)]">
                    {activeLyric ?? (media.artist || media.album || "System Media")}
                  </div>
                </div>
              </div>

              {/* YouTube-Music-Style Animated Wavy Visual Progress Bar */}
              {duration > 0 && (
                <div className="mt-2 flex flex-col gap-0.5">
                  <WavyMediaProgress
                    positionSecs={clampedPos}
                    durationSecs={duration}
                    isPlaying={isPlaying}
                    accentColor={accentHex}
                  />
                  <div className="font-mono-tabular -mt-0.5 flex justify-between text-[10.5px] text-[var(--island-text-muted)]">
                    <span>{formatClock(clampedPos)}</span>
                    <span>-{formatClock(Math.max(0, duration - clampedPos))}</span>
                  </div>
                </div>
              )}

              <div className="mt-1 flex items-center justify-center gap-3.5">
                <button
                  type="button"
                  disabled={!media.canPrevious}
                  onClick={() => onMediaCommand({ action: "previous" })}
                  className="island-focus-ring flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-90 disabled:cursor-default disabled:opacity-35"
                  aria-label="Previous track"
                >
                  <SkipBack className="h-4 w-4" strokeWidth={2} />
                </button>

                <button
                  type="button"
                  disabled={!media.canPlayPause}
                  onClick={() => onMediaCommand({ action: "togglePlayPause" })}
                  className="island-focus-ring flex h-9 w-9 cursor-pointer items-center justify-center rounded-full shadow-md transition-transform duration-150 hover:scale-105 active:scale-92 disabled:cursor-default disabled:opacity-40"
                  style={{
                    backgroundColor: "var(--island-play-bg)",
                    color: "var(--island-play-fg)",
                  }}
                  aria-label={isPlaying ? "Pause" : "Play"}
                >
                  {isPlaying ? (
                    <Pause className="h-4 w-4 fill-current" />
                  ) : (
                    <Play className="h-4 w-4 translate-x-[1px] fill-current" />
                  )}
                </button>

                <button
                  type="button"
                  disabled={!media.canNext}
                  onClick={() => onMediaCommand({ action: "next" })}
                  className="island-focus-ring flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-90 disabled:cursor-default disabled:opacity-35"
                  aria-label="Next track"
                >
                  <SkipForward className="h-4 w-4" strokeWidth={2} />
                </button>
              </div>
            </div>
          ) : (
            <div
              className="flex flex-1 flex-col justify-between rounded-[18px] px-3.5 py-3"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
                boxShadow: "inset 0 1px 0 var(--island-inset-rim)",
              }}
            >
              <div className="flex items-baseline justify-between gap-2">
                <div className="font-mono-tabular text-[24px] leading-none font-semibold tracking-[-0.03em] text-[var(--island-text-primary)]">
                  {telemetry.timeFull}
                </div>
                {hasSession ? (
                  <button
                    type="button"
                    onClick={() => setPeekTelemetry(false)}
                    className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-semibold text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
                    style={{
                      backgroundColor: "var(--island-surface-active)",
                      border: "1px solid var(--island-hairline)",
                    }}
                    title="Return to active media card"
                  >
                    <Music2 className="h-2.5 w-2.5" style={{ color: accentHex }} />
                    Media
                  </button>
                ) : (
                  <span className="truncate text-[11px] text-[var(--island-text-secondary)]">
                    {telemetry.dateLabel}
                  </span>
                )}
              </div>

              <div className="mt-2 grid grid-cols-2 gap-3">
                <MetricMeter
                  label="CPU"
                  value={`${Math.round(telemetry.cpuPercent)}%`}
                  fraction={telemetry.cpuPercent / 100}
                  color="var(--island-accent-sky)"
                />
                <MetricMeter
                  label="RAM"
                  value={
                    telemetry.ramTotalGb > 0
                      ? `${telemetry.ramUsedGb.toFixed(1)}/${telemetry.ramTotalGb.toFixed(0)}G`
                      : `${Math.round(telemetry.ramPercent)}%`
                  }
                  fraction={telemetry.ramPercent / 100}
                  color="var(--island-accent-violet)"
                />
              </div>

              {showNetworkSpeed ? (
                <div
                  className="mt-2 flex flex-col gap-1 rounded-[11px] px-2.5 py-1.5"
                  style={{
                    backgroundColor: "var(--island-card-subtle)",
                    border: "1px solid var(--island-hairline)",
                  }}
                  title={`24s peak download: ${formatNetSpeed(peakDownBps)}`}
                >
                  <div className="flex items-center justify-between gap-2 text-[10.5px]">
                    <span className="inline-flex items-center gap-1.5 font-semibold tracking-[0.06em] text-[var(--island-text-muted)] uppercase">
                      <span
                        className="h-1.5 w-1.5 rounded-full transition-colors"
                        style={{
                          backgroundColor: netActive
                            ? "var(--island-accent-sky)"
                            : "var(--island-track)",
                          boxShadow: netActive ? "0 0 8px var(--island-accent-sky)" : "none",
                        }}
                      />
                      NET
                    </span>
                    <div className="font-mono-tabular flex items-center gap-2.5 font-medium">
                      <span
                        className="inline-flex items-center gap-0.5"
                        style={{ color: "var(--island-accent-sky)" }}
                      >
                        <ArrowDown className="h-2.5 w-2.5 shrink-0" strokeWidth={2.4} />
                        {formatNetSpeed(telemetry.netDownBps)}
                      </span>
                      <span
                        className="inline-flex items-center gap-0.5"
                        style={{ color: "var(--island-accent-emerald)" }}
                      >
                        <ArrowUp className="h-2.5 w-2.5 shrink-0" strokeWidth={2.4} />
                        {formatNetSpeed(telemetry.netUpBps)}
                      </span>
                    </div>
                  </div>
                  <NetworkSparkline
                    downHistory={netDownHistory}
                    upHistory={netUpHistory}
                    width={320}
                    height={32}
                    className="h-[32px] w-full"
                  />
                </div>
              ) : (
                <div className="mt-2 text-[11px] text-[var(--island-text-muted)]">
                  Ready for media · Network speed hidden in Settings
                </div>
              )}
            </div>
          )}

          {/* Custom Hardware WASAPI Volume Bar + Output Device Switcher */}
          <div
            className="relative flex h-10 min-w-0 items-center gap-2.5 rounded-[13px] px-3"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            <button
              type="button"
              onClick={onToggleMute}
              className="island-focus-ring flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] transition-colors hover:text-[var(--island-text-primary)] active:scale-90"
              title={audio.muted ? "Unmute" : "Mute"}
              aria-label={audio.muted ? "Unmute audio" : "Mute audio"}
            >
              {audio.muted || audio.volumePercent === 0 ? (
                <VolumeX className="h-4 w-4 text-[var(--island-danger)]" strokeWidth={1.85} />
              ) : (
                <Volume2 className="h-4 w-4" strokeWidth={1.85} />
              )}
            </button>

            <FluidSlider
              value={audio.muted ? 0 : audio.volumePercent}
              min={0}
              max={100}
              step={1}
              ariaLabel="Master Volume"
              accentColor="var(--island-text-primary)"
              onChange={onSetVolume}
            />

            <span className="font-mono-tabular w-6 text-right text-[11px] font-medium text-[var(--island-text-secondary)]">
              {audio.muted ? 0 : audio.volumePercent}
            </span>

            {audio.hasMic && (
              <button
                type="button"
                onClick={onToggleMicMute}
                className="island-focus-ring flex h-[26px] w-[26px] shrink-0 cursor-pointer items-center justify-center rounded-[8px] transition-colors hover:bg-[var(--island-surface-hover)] active:scale-90"
                style={{
                  backgroundColor: audio.micMuted
                    ? "var(--island-badge-danger-bg)"
                    : "var(--island-surface-active)",
                  border: audio.micMuted
                    ? "1px solid var(--island-badge-danger-border)"
                    : "1px solid var(--island-hairline)",
                  color: audio.micMuted
                    ? "var(--island-danger)"
                    : "var(--island-text-secondary)",
                }}
                title={audio.micMuted ? "Unmute microphone" : "Mute microphone"}
                aria-label={audio.micMuted ? "Unmute microphone" : "Mute microphone"}
              >
                {audio.micMuted ? (
                  <MicOff className="h-3.5 w-3.5" strokeWidth={2} />
                ) : (
                  <Mic className="h-3.5 w-3.5" strokeWidth={1.85} />
                )}
              </button>
            )}

            <div className="relative flex items-center gap-1.5">
              <button
                type="button"
                onClick={toggleMixer}
                aria-label="Per-app audio mixer"
                aria-expanded={mixerOpen}
                title="Per-app volume mixer"
                className="island-focus-ring flex h-[26px] w-[26px] shrink-0 cursor-pointer items-center justify-center rounded-[8px] transition-colors hover:bg-[var(--island-surface-hover)] active:scale-90"
                style={{
                  backgroundColor: mixerOpen
                    ? "var(--island-badge-info-bg)"
                    : "var(--island-surface-active)",
                  border: mixerOpen
                    ? "1px solid var(--island-badge-info-border)"
                    : "1px solid var(--island-hairline)",
                  color: mixerOpen
                    ? "var(--island-accent-sky)"
                    : "var(--island-text-secondary)",
                }}
              >
                <SlidersHorizontal className="h-3.5 w-3.5" strokeWidth={1.9} />
              </button>

              <button
                type="button"
                onClick={() => {
                  setMixerOpen(false);
                  setDeviceMenuOpen((v) => !v);
                }}
                aria-label="Select audio output device"
                aria-expanded={deviceMenuOpen}
                className="island-focus-ring flex h-[26px] max-w-[104px] cursor-pointer items-center gap-1 rounded-[8px] px-2 text-[11px] font-medium text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
                style={{
                  backgroundColor: "var(--island-surface-active)",
                  border: "1px solid var(--island-hairline)",
                }}
              >
                <span className="truncate">{audio.defaultDeviceName || "Speakers"}</span>
                <ChevronDown
                  className="h-3 w-3 shrink-0 opacity-70 transition-transform duration-150"
                  style={{ transform: deviceMenuOpen ? "rotate(180deg)" : "none" }}
                  strokeWidth={2}
                />
              </button>

              {mixerOpen && (
                <div
                  className="tab-enter absolute right-0 bottom-8 z-30 w-[268px] overflow-hidden rounded-[14px] p-2.5 shadow-2xl"
                  style={{
                    backgroundColor: "var(--island-popover)",
                    border: "1px solid var(--island-hairline)",
                  }}
                >
                  <div className="mb-2 flex items-center justify-between px-0.5">
                    <span className="text-[10.5px] font-bold tracking-[0.06em] text-[var(--island-text-secondary)] uppercase">
                      App Volume Mixer
                    </span>
                    <span className="font-mono-tabular text-[10px] text-[var(--island-text-muted)]">
                      {appSessions.length} {appSessions.length === 1 ? "app" : "apps"}
                    </span>
                  </div>
                  {loadingMixer && appSessions.length === 0 ? (
                    <div className="py-3 text-center text-[11px] text-[var(--island-text-muted)]">
                      Scanning audio apps...
                    </div>
                  ) : appSessions.length === 0 ? (
                    <div className="py-3 text-center text-[11px] text-[var(--island-text-muted)]">
                      No active audio apps right now
                    </div>
                  ) : (
                    <div className="island-scroll flex max-h-[168px] flex-col gap-2 overflow-y-auto pr-0.5">
                      {appSessions.map((sess) => (
                        <div key={sess.pid} className="flex flex-col gap-1">
                          <div className="flex items-center justify-between gap-2 text-[11px]">
                            <span className="inline-flex min-w-0 items-center gap-1.5 font-medium text-[var(--island-text-primary)]">
                              <span
                                className="h-1.5 w-1.5 shrink-0 rounded-full"
                                style={{
                                  backgroundColor: sess.active
                                    ? "var(--island-ok)"
                                    : "var(--island-track)",
                                }}
                              />
                              <span className="truncate">{sess.name}</span>
                            </span>
                            <span className="font-mono-tabular shrink-0 text-[10.5px] text-[var(--island-text-secondary)]">
                              {sess.muted ? "Mute" : `${sess.volumePercent}%`}
                            </span>
                          </div>
                          <div className="flex items-center gap-2">
                            <button
                              type="button"
                              onClick={() => {
                                setAppSessions((prev) =>
                                  prev.map((p) =>
                                    p.pid === sess.pid ? { ...p, muted: !p.muted } : p
                                  )
                                );
                                void toggleAppSessionMute(sess.pid).then(setAppSessions);
                              }}
                              className="island-focus-ring flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--island-text-secondary)] hover:text-[var(--island-text-primary)]"
                              title={sess.muted ? `Unmute ${sess.name}` : `Mute ${sess.name}`}
                            >
                              {sess.muted || sess.volumePercent === 0 ? (
                                <VolumeX className="h-3.5 w-3.5 text-[var(--island-danger)]" />
                              ) : (
                                <Volume2 className="h-3.5 w-3.5" />
                              )}
                            </button>
                            <FluidSlider
                              value={sess.muted ? 0 : sess.volumePercent}
                              min={0}
                              max={100}
                              step={1}
                              wheelStep={5}
                              ariaLabel={`${sess.name} volume`}
                              accentColor="var(--island-accent-sky)"
                              onChange={(pct) => {
                                setAppSessions((prev) =>
                                  prev.map((p) =>
                                    p.pid === sess.pid
                                      ? { ...p, volumePercent: pct, muted: pct === 0 ? p.muted : false }
                                      : p
                                  )
                                );
                                void setAppSessionVolume(sess.pid, pct);
                              }}
                              onCommit={(pct) => {
                                void setAppSessionVolume(sess.pid, pct).then(setAppSessions);
                              }}
                            />
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {deviceMenuOpen && audio.devices.length > 0 && (
                <div
                  className="tab-enter absolute right-0 bottom-8 z-30 min-w-[195px] overflow-hidden rounded-[13px] p-1 shadow-2xl"
                  style={{
                    backgroundColor: "var(--island-popover)",
                    border: "1px solid var(--island-hairline)",
                  }}
                >
                  {audio.devices.map((dev) => (
                    <button
                      key={dev.id}
                      type="button"
                      onClick={() => {
                        onSelectAudioDevice(dev.id);
                        setDeviceMenuOpen(false);
                      }}
                      className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[9px] px-2.5 py-1.5 text-left text-[11.5px] transition-colors hover:bg-[var(--island-surface-hover)]"
                      style={{
                        color: dev.isDefault
                          ? "var(--island-text-primary)"
                          : "var(--island-text-secondary)",
                        fontWeight: dev.isDefault ? 600 : 500,
                      }}
                    >
                      <span className="truncate">{dev.name}</span>
                      {dev.isDefault && (
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: "var(--island-ok)" }}
                        />
                      )}
                    </button>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Right column: Customizable 2x4 Tactile Quick Action Grid */}
        <div className="relative min-w-0">
          <div className="grid min-w-0 grid-cols-2 gap-2">
            {visibleTiles.map((id, slotIdx) => {
              const meta = TILE_MAP[id] ?? TILE_MAP.area;
              const activeRecord = id === "record" && isRecording;
              const activeMicMuted = id === "micMute" && audio.micMuted;
              const activeStopwatch = id === "stopwatch" && stopwatchRunning;
              const activeAwake = id === "keepAwake" && keepAwake.active;
              const TileIcon =
                id === "micMute"
                  ? audio.micMuted
                    ? MicOff
                    : Mic
                  : id === "darkMode"
                    ? isWindowsDark
                      ? Sun
                      : Moon
                    : meta.Icon;
              const label = activeRecord
                ? "Stop rec"
                : activeMicMuted
                  ? "Unmute mic"
                  : activeAwake
                    ? keepAwake.autoApp
                      ? `Auto · ${keepAwake.autoApp}`
                      : keepAwake.remainingSecs !== null
                        ? `Awake ${Math.max(1, Math.ceil(keepAwake.remainingSecs / 60))}m`
                        : "Awake ∞"
                    : id === "darkMode"
                      ? isWindowsDark
                        ? "Light mode"
                        : "Dark mode"
                      : meta.label;
              const isDangerActive = activeRecord || activeMicMuted;

              return (
                <button
                  key={`${slotIdx}-${id}`}
                  type="button"
                  onClick={() => onQuickAction(id)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setEditingSlot(slotIdx);
                  }}
                  title={`${label} (Right-click to swap tile)`}
                  className="island-focus-ring group flex h-[48px] cursor-pointer items-center gap-2 rounded-[13px] px-2 text-left transition-all duration-150 hover:-translate-y-[0.5px] hover:bg-[var(--island-surface-hover)] active:scale-[0.97]"
                  style={{
                    backgroundColor: isDangerActive
                      ? "var(--island-badge-danger-bg)"
                      : activeAwake
                        ? "var(--island-badge-warn-bg)"
                        : activeStopwatch
                          ? "var(--island-badge-info-bg)"
                          : "var(--island-surface)",
                    border: isDangerActive
                      ? "1px solid var(--island-badge-danger-border)"
                      : activeAwake
                        ? "1px solid var(--island-badge-warn-border)"
                        : activeStopwatch
                          ? "1px solid var(--island-badge-info-border)"
                          : "1px solid var(--island-hairline)",
                    boxShadow: "inset 0 1px 0 var(--island-inset-rim)",
                  }}
                >
                  <span
                    className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[8px] transition-transform duration-150 group-hover:scale-105"
                    style={{
                      backgroundColor: isDangerActive
                        ? "var(--island-badge-danger-bg)"
                        : activeAwake
                          ? "var(--island-badge-warn-bg)"
                          : `color-mix(in srgb, ${meta.tint} 15%, transparent)`,
                      color: isDangerActive
                        ? "var(--island-danger)"
                        : activeAwake
                          ? "var(--island-warn)"
                          : meta.tint,
                    }}
                  >
                    {activeRecord ? (
                      <Square className="h-[13px] w-[13px] fill-current" strokeWidth={2} />
                    ) : (
                      <TileIcon className="h-[14px] w-[14px]" strokeWidth={1.85} />
                    )}
                  </span>
                  <span className="min-w-0 flex-1 truncate text-[11.5px] font-medium text-[var(--island-text-primary)]">
                    {label}
                  </span>
                  {(activeRecord || activeStopwatch || activeAwake) && (
                    <span
                      className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full"
                      style={{
                        backgroundColor: activeRecord
                          ? "var(--island-danger)"
                          : activeAwake
                            ? "var(--island-warn)"
                            : "var(--island-accent-cyan)",
                      }}
                    />
                  )}
                </button>
              );
            })}
          </div>

          {/* Inline 2x4 Slot Customizer Overlay (0 idle DOM when closed) */}
          {editingSlot !== null && (
            <div
              className="tab-enter absolute inset-0 z-30 flex flex-col justify-between rounded-[14px] p-2.5 shadow-2xl"
              style={{
                backgroundColor: "var(--island-popover)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div className="flex items-center justify-between gap-1.5">
                <span className="text-[10.5px] font-bold tracking-[0.06em] text-[var(--island-text-secondary)] uppercase">
                  Slot {editingSlot + 1} · Pick Tile
                </span>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => {
                      onUpdateHomeTiles([...DEFAULT_HOME_TILES]);
                      setEditingSlot(null);
                    }}
                    className="island-focus-ring inline-flex cursor-pointer items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[10px] font-semibold text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
                    title="Reset all 8 tiles to defaults"
                  >
                    <RotateCcw className="h-2.5 w-2.5" />
                    Reset
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditingSlot(null)}
                    className="island-focus-ring inline-flex cursor-pointer items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[10px] font-semibold text-[var(--island-text-primary)]"
                    style={{ backgroundColor: "var(--island-surface-active)" }}
                  >
                    <Check className="h-2.5 w-2.5" />
                    Done
                  </button>
                </div>
              </div>

              <div className="island-scroll mt-1.5 grid flex-1 grid-cols-2 gap-1 overflow-y-auto pr-0.5">
                {ALL_HOME_TILES.map(({ id, label, Icon, tint }) => {
                  const isCurrent = visibleTiles[editingSlot] === id;
                  const alreadyInGrid = visibleTiles.includes(id);
                  return (
                    <button
                      key={id}
                      type="button"
                      onClick={() => assignTileAtSlot(editingSlot, id)}
                      className="island-focus-ring flex cursor-pointer items-center gap-1.5 rounded-[8px] px-2 py-1 text-left text-[10.5px] font-medium transition-colors hover:bg-[var(--island-surface-hover)]"
                      style={{
                        backgroundColor: isCurrent
                          ? "var(--island-surface-active)"
                          : "var(--island-surface)",
                        border: isCurrent
                          ? "1px solid var(--island-accent-dynamic)"
                          : "1px solid var(--island-hairline)",
                        color: "var(--island-text-primary)",
                        opacity: alreadyInGrid && !isCurrent ? 0.72 : 1,
                      }}
                    >
                      <Icon className="h-3 w-3 shrink-0" style={{ color: tint }} strokeWidth={2} />
                      <span className="min-w-0 flex-1 truncate">{label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Bottom Live Quick App Launcher Dock (drag-to-reorder persisted in SQLite) */}
      <div
        className="flex h-12 items-center justify-between gap-2 rounded-[14px] px-2.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="no-scrollbar flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto overflow-y-hidden py-1">
          {pinnedApps.map((app) => {
            const isDragging = dragAppId === app.id;
            const isDropTarget = dropAppId === app.id && dragAppId !== app.id;
            return (
              <button
                key={app.id}
                type="button"
                draggable
                onDragStart={(e) => {
                  setDragAppId(app.id);
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", String(app.id));
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  e.dataTransfer.dropEffect = "move";
                  if (dropAppId !== app.id) setDropAppId(app.id);
                }}
                onDragLeave={() => {
                  if (dropAppId === app.id) setDropAppId(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  handleDockDrop(app.id);
                }}
                onDragEnd={() => {
                  setDragAppId(null);
                  setDropAppId(null);
                }}
                onClick={() => onLaunchApp(app.id)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  onRemoveApp(app.id);
                }}
                title={`${app.name} (Drag to reorder · Right-click to unpin)`}
                aria-label={`Launch ${app.name}`}
                className="island-focus-ring flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[9px] transition-all duration-150 hover:scale-105 hover:bg-[var(--island-surface-hover)] active:scale-95"
                style={{
                  opacity: isDragging ? 0.45 : 1,
                  boxShadow: isDropTarget
                    ? "inset 0 0 0 1.5px var(--island-accent-dynamic)"
                    : "none",
                }}
              >
                {app.iconDataUrl ? (
                  <img
                    src={app.iconDataUrl}
                    alt={app.name}
                    className="h-6 w-6 object-contain"
                    draggable={false}
                  />
                ) : (
                  <span className="text-[11px] font-bold text-[var(--island-text-secondary)]">
                    {app.name.slice(0, 2).toUpperCase()}
                  </span>
                )}
              </button>
            );
          })}

          <button
            type="button"
            onClick={onPinApp}
            className="island-focus-ring flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[9px] border border-dashed border-[var(--island-hairline)] text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] active:scale-95"
            title="Pin an application (.exe / .lnk)"
            aria-label="Pin an application"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
          </button>

          <button
            type="button"
            onClick={() => setEditingSlot((cur) => (cur === null ? 0 : null))}
            className="island-focus-ring flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-[8px] text-[var(--island-text-muted)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
            style={{
              backgroundColor:
                editingSlot !== null ? "var(--island-surface-active)" : "transparent",
              color:
                editingSlot !== null
                  ? "var(--island-accent-dynamic)"
                  : "var(--island-text-muted)",
            }}
            title="Customize 2×4 Home action tiles (or right-click any tile)"
            aria-label="Customize Home action tiles"
          >
            <Pencil className="h-3.5 w-3.5" strokeWidth={1.85} />
          </button>
        </div>

        {showNetworkSpeed ? (
          <button
            type="button"
            onClick={() => {
              if (hasSession) setPeekTelemetry((v) => !v);
            }}
            aria-label={
              hasSession
                ? peekTelemetry
                  ? "Show media player card"
                  : "Peek live system telemetry"
                : "Network throughput"
            }
            className={`island-focus-ring font-mono-tabular flex shrink-0 items-center gap-2 rounded-[10px] px-2 py-1 text-[10.5px] font-medium transition-colors ${
              hasSession ? "cursor-pointer hover:bg-[var(--island-surface-hover)]" : "cursor-default"
            }`}
            style={{
              backgroundColor:
                hasSession && peekTelemetry
                  ? "var(--island-badge-info-bg)"
                  : "var(--island-card-subtle)",
              border:
                hasSession && peekTelemetry
                  ? "1px solid var(--island-badge-info-border)"
                  : "1px solid var(--island-hairline)",
            }}
            title={
              hasSession
                ? peekTelemetry
                  ? "Show Media Card"
                  : "Peek live CPU, RAM & Network graph"
                : "Real-time network download / upload throughput"
            }
          >
            {hasSession && (
              <ActivityIcon
                className="h-3 w-3 shrink-0"
                style={{
                  color: peekTelemetry
                    ? "var(--island-accent-sky)"
                    : "var(--island-text-muted)",
                }}
                strokeWidth={2}
              />
            )}
            <NetworkSparkline
              downHistory={netDownHistory}
              upHistory={netUpHistory}
              width={44}
              height={16}
              className="h-[16px] w-[44px] shrink-0"
            />
            <span
              className="inline-flex items-center gap-0.5"
              style={{ color: "var(--island-accent-sky)" }}
            >
              <ArrowDown className="h-2.5 w-2.5 shrink-0" strokeWidth={2.4} />
              {formatCompactRate(telemetry.netDownBps)}
            </span>
            <span
              className="inline-flex items-center gap-0.5"
              style={{ color: "var(--island-accent-emerald)" }}
            >
              <ArrowUp className="h-2.5 w-2.5 shrink-0" strokeWidth={2.4} />
              {formatCompactRate(telemetry.netUpBps)}
            </span>
          </button>
        ) : (
          <span className="hidden pr-1 text-[10.5px] text-[var(--island-text-muted)] sm:inline">
            Right-click icon to unpin
          </span>
        )}
      </div>
    </div>
  );
}

function MetricMeter({
  label,
  value,
  fraction,
  color,
}: {
  label: string;
  value: string;
  fraction: number;
  color: string;
}) {
  const clamped = Math.max(0, Math.min(1, fraction));
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between text-[11px]">
        <span className="text-[var(--island-text-secondary)]">{label}</span>
        <span className="font-mono-tabular text-[var(--island-text-primary)]">{value}</span>
      </div>
      <div
        className="h-1.5 overflow-hidden rounded-full"
        style={{ backgroundColor: "var(--island-track)" }}
      >
        <div
          className="h-full rounded-full transition-all duration-300"
          style={{ width: `${Math.max(4, clamped * 100)}%`, backgroundColor: color }}
        />
      </div>
    </div>
  );
}
