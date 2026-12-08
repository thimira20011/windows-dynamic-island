import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  Crop,
  Disc3,
  Eraser,
  Monitor,
  Pause,
  Pipette,
  Play,
  Plus,
  QrCode,
  ScanText,
  Search,
  SkipBack,
  SkipForward,
  Video,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useEffect, useState } from "react";
import type {
  AudioState,
  MediaCommand,
  MediaSnapshot,
  PinnedApp,
  SystemTelemetry,
} from "../types";
import { FluidSlider } from "./FluidSlider";

interface HomeTabProps {
  media: MediaSnapshot;
  audio: AudioState;
  telemetry: SystemTelemetry;
  pinnedApps: PinnedApp[];
  accentHex: string;
  livePositionSecs: number;
  activeLyric: string | null;
  showNetworkSpeed: boolean;
  onMediaCommand: (cmd: MediaCommand) => void;
  onSeekMedia: (positionSecs: number) => void;
  onSetVolume: (pct: number) => void;
  onToggleMute: () => void;
  onSelectAudioDevice: (id: string) => void;
  onStripPlainText: () => void;
  onPinApp: () => void;
  onLaunchApp: (id: number) => void;
  onRemoveApp: (id: number) => void;
  onNotice: (message: string) => void;
}

const QUICK_ACTIONS = [
  { id: "area", label: "Area", Icon: Crop, phase: "Phase 6", live: false },
  { id: "fullscreen", label: "Full screen", Icon: Monitor, phase: "Phase 6", live: false },
  { id: "ocr", label: "Screen text", Icon: ScanText, phase: "Phase 6", live: false },
  { id: "qr", label: "QR code", Icon: QrCode, phase: "Phase 6", live: false },
  { id: "color", label: "Color picker", Icon: Pipette, phase: "Phase 6", live: false },
  { id: "plain", label: "Plain text", Icon: Eraser, phase: "live", live: true },
  { id: "record", label: "Record screen", Icon: Video, phase: "Phase 6", live: false },
  { id: "command", label: "Command", Icon: Search, phase: "Phase 7", live: false },
] as const;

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

export function HomeTab({
  media,
  audio,
  telemetry,
  pinnedApps,
  accentHex,
  livePositionSecs,
  activeLyric,
  showNetworkSpeed,
  onMediaCommand,
  onSeekMedia,
  onSetVolume,
  onToggleMute,
  onSelectAudioDevice,
  onStripPlainText,
  onPinApp,
  onLaunchApp,
  onRemoveApp,
  onNotice,
}: HomeTabProps) {
  const [deviceMenuOpen, setDeviceMenuOpen] = useState(false);
  const [scrubSecs, setScrubSecs] = useState<number | null>(null);

  useEffect(() => {
    setScrubSecs(null);
  }, [media.title, media.artist]);

  const isPlaying = media.status === "playing";
  const hasSession =
    (media.status === "playing" || media.status === "paused") &&
    (media.title.length > 0 || media.artist.length > 0);

  const duration = media.durationSecs > 0 ? media.durationSecs : 0;
  const clampedPos = duration > 0 ? Math.min(duration, Math.max(0, livePositionSecs)) : 0;
  const displayPos = scrubSecs !== null ? Math.min(duration, Math.max(0, scrubSecs)) : clampedPos;

  return (
    <div className="tab-enter flex flex-col gap-2.5">
      <div className="grid min-w-0 grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)] gap-2.5">
        {/* Left column: Rich Media / Telemetry Card + Custom Hardware WASAPI Bar */}
        <div className="flex min-w-0 flex-col gap-2.5">
          {hasSession ? (
            <div
              className="relative flex min-w-0 flex-1 flex-col justify-between overflow-hidden rounded-[18px] p-3.5"
              style={{
                backgroundColor: "var(--island-surface)",
                backgroundImage: `radial-gradient(circle at 16% 24%, ${accentHex}30, transparent 62%)`,
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div className="flex min-w-0 items-center gap-3.5">
                {media.artworkDataUrl ? (
                  <img
                    src={media.artworkDataUrl}
                    alt={media.album || media.title}
                    className="h-[68px] w-[68px] shrink-0 rounded-[14px] object-cover ring-1 ring-white/15"
                    style={{ boxShadow: `0 8px 22px -6px ${accentHex}66` }}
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
                      className="text-[10px] font-bold tracking-[0.09em] uppercase"
                      style={{ color: accentHex }}
                    >
                      {media.sourceApp || "MEDIA"}
                    </span>
                    {!isPlaying && (
                      <span className="rounded bg-white/8 px-1.5 py-[1px] text-[9px] font-semibold tracking-wide text-[var(--island-text-muted)] uppercase">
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

              {/* Fluid Scrubbable Timeline */}
              {duration > 0 && (
                <div className="mt-2 flex flex-col gap-0.5">
                  <FluidSlider
                    value={displayPos}
                    min={0}
                    max={duration}
                    step={1}
                    ariaLabel="Track progress"
                    accentColor={accentHex}
                    onChange={(nextSecs) => setScrubSecs(nextSecs)}
                    onCommit={(finalSecs) => {
                      const target = Math.round(finalSecs);
                      setScrubSecs(null);
                      onSeekMedia(target);
                    }}
                  />
                  <div className="font-mono-tabular -mt-0.5 flex justify-between text-[10px] text-[var(--island-text-muted)]">
                    <span>{formatClock(displayPos)}</span>
                    <span>-{formatClock(Math.max(0, duration - displayPos))}</span>
                  </div>
                </div>
              )}

              <div className="mt-1 flex items-center justify-center gap-3.5">
                <button
                  type="button"
                  disabled={!media.canPrevious}
                  onClick={() => onMediaCommand({ action: "previous" })}
                  className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-90 disabled:cursor-default disabled:opacity-35"
                  aria-label="Previous track"
                >
                  <SkipBack className="h-4 w-4" strokeWidth={2} />
                </button>

                <button
                  type="button"
                  disabled={!media.canPlayPause}
                  onClick={() => onMediaCommand({ action: "togglePlayPause" })}
                  className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-full shadow-md transition-transform duration-150 hover:scale-105 active:scale-92 disabled:cursor-default disabled:opacity-40"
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
                  className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-90 disabled:cursor-default disabled:opacity-35"
                  aria-label="Next track"
                >
                  <SkipForward className="h-4 w-4" strokeWidth={2} />
                </button>
              </div>
            </div>
          ) : (
            <div
              className="flex flex-1 flex-col justify-between rounded-[18px] p-4"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div>
                <div className="font-mono-tabular text-[28px] leading-none font-semibold tracking-[-0.03em] text-[var(--island-text-primary)]">
                  {telemetry.timeFull}
                </div>
                <div className="mt-1.5 text-[12px] text-[var(--island-text-secondary)]">
                  {telemetry.dateLabel} · Ready for media
                </div>
              </div>

              <div className="mt-3 grid grid-cols-2 gap-3">
                <MetricMeter
                  label="CPU"
                  value={`${Math.round(telemetry.cpuPercent)}%`}
                  fraction={telemetry.cpuPercent / 100}
                  color="#38bdf8"
                />
                <MetricMeter
                  label="RAM"
                  value={
                    telemetry.ramTotalGb > 0
                      ? `${telemetry.ramUsedGb.toFixed(1)}/${telemetry.ramTotalGb.toFixed(0)}G`
                      : `${Math.round(telemetry.ramPercent)}%`
                  }
                  fraction={telemetry.ramPercent / 100}
                  color="#a78bfa"
                />
              </div>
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
              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] transition-colors hover:text-[var(--island-text-primary)] active:scale-90"
              title={audio.muted ? "Unmute" : "Mute"}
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

            <div className="relative">
              <button
                type="button"
                onClick={() => setDeviceMenuOpen((v) => !v)}
                className="flex h-[26px] max-w-[116px] cursor-pointer items-center gap-1 rounded-[8px] px-2 text-[11px] font-medium text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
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

        {/* Right column: Symmetrical 2x4 Tactile Quick Action Grid */}
        <div className="grid min-w-0 grid-cols-2 gap-2">
          {QUICK_ACTIONS.map(({ id, label, Icon, phase, live }) => (
            <button
              key={id}
              type="button"
              onClick={() => {
                if (id === "plain") {
                  onStripPlainText();
                } else {
                  onNotice(`${label} unlocks in ${phase}`);
                }
              }}
              className="group flex h-[48px] cursor-pointer items-center gap-2 rounded-[13px] px-2 text-left transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-[0.97]"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <span
                className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[8px] transition-colors duration-150 group-hover:bg-[var(--island-surface-active)]"
                style={{
                  backgroundColor: "rgba(255, 255, 255, 0.04)",
                  color: live
                    ? "var(--island-text-primary)"
                    : "var(--island-text-secondary)",
                }}
              >
                <Icon className="h-[14px] w-[14px]" strokeWidth={1.8} />
              </span>
              <span className="min-w-0 flex-1 truncate text-[11.5px] font-medium text-[var(--island-text-primary)]">
                {label}
              </span>
              {live && (
                <span
                  className="h-1.5 w-1.5 shrink-0 rounded-full"
                  style={{ backgroundColor: "var(--island-ok)" }}
                />
              )}
            </button>
          ))}
        </div>
      </div>

      {/* Bottom Live Quick App Launcher Dock */}
      <div
        className="flex h-12 items-center justify-between gap-2 rounded-[14px] px-2.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="no-scrollbar flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto overflow-y-hidden py-1">
          {pinnedApps.map((app) => (
            <button
              key={app.id}
              type="button"
              onClick={() => onLaunchApp(app.id)}
              onContextMenu={(e) => {
                e.preventDefault();
                onRemoveApp(app.id);
              }}
              title={`${app.name} (Right-click to unpin)`}
              className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[9px] transition-all duration-150 hover:scale-105 hover:bg-[var(--island-surface-hover)] active:scale-95"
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
          ))}

          <button
            type="button"
            onClick={onPinApp}
            className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[9px] border border-dashed border-[var(--island-hairline)] text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] active:scale-95"
            title="Pin an application (.exe / .lnk)"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        {showNetworkSpeed ? (
          <div
            className="font-mono-tabular flex shrink-0 items-center gap-2.5 rounded-[9px] px-2.5 py-1 text-[10.5px] font-medium"
            style={{
              backgroundColor: "rgba(255, 255, 255, 0.035)",
              border: "1px solid var(--island-hairline)",
            }}
            title="Real-time network download / upload throughput"
          >
            <span className="inline-flex items-center gap-1 text-sky-400">
              <ArrowDown className="h-3 w-3 shrink-0" strokeWidth={2.25} />
              {formatNetSpeed(telemetry.netDownBps)}
            </span>
            <span
              className="h-3 w-[1px]"
              style={{ backgroundColor: "var(--island-hairline)" }}
              aria-hidden="true"
            />
            <span className="inline-flex items-center gap-1 text-emerald-400">
              <ArrowUp className="h-3 w-3 shrink-0" strokeWidth={2.25} />
              {formatNetSpeed(telemetry.netUpBps)}
            </span>
          </div>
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
      <div className="h-1.5 overflow-hidden rounded-full bg-white/10">
        <div
          className="h-full rounded-full transition-all duration-300"
          style={{ width: `${Math.max(4, clamped * 100)}%`, backgroundColor: color }}
        />
      </div>
    </div>
  );
}
