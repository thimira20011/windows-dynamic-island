import {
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
import { useState } from "react";
import type {
  AudioState,
  MediaCommand,
  MediaSnapshot,
  PinnedApp,
  SystemTelemetry,
} from "../types";

interface HomeTabProps {
  media: MediaSnapshot;
  audio: AudioState;
  telemetry: SystemTelemetry;
  pinnedApps: PinnedApp[];
  accentHex: string;
  livePositionSecs: number;
  activeLyric: string | null;
  onMediaCommand: (cmd: MediaCommand) => void;
  onSetVolume: (pct: number) => void;
  onToggleMute: () => void;
  onSelectAudioDevice: (id: string) => void;
  onStripPlainText: () => void;
  onPinApp: () => void;
  onLaunchApp: (path: string) => void;
  onRemoveApp: (id: number) => void;
  onNotice: (message: string) => void;
}

const QUICK_ACTIONS = [
  { id: "area", label: "Area", Icon: Crop, phase: "Phase 6" },
  { id: "fullscreen", label: "Full screen", Icon: Monitor, phase: "Phase 6" },
  { id: "ocr", label: "Screen text", Icon: ScanText, phase: "Phase 6" },
  { id: "qr", label: "QR code", Icon: QrCode, phase: "Phase 6" },
  { id: "color", label: "Color picker", Icon: Pipette, phase: "Phase 6" },
  { id: "plain", label: "Plain text", Icon: Eraser, phase: "live" },
  { id: "record", label: "Record screen", Icon: Video, phase: "Phase 6" },
  { id: "command", label: "Command", Icon: Search, phase: "Phase 7" },
] as const;

function formatClock(secs: number): string {
  const safe = Math.max(0, Math.floor(secs));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function HomeTab({
  media,
  audio,
  telemetry,
  pinnedApps,
  accentHex,
  livePositionSecs,
  activeLyric,
  onMediaCommand,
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

  const isPlaying = media.status === "playing";
  const hasSession =
    (media.status === "playing" || media.status === "paused") &&
    (media.title.length > 0 || media.artist.length > 0);

  const duration = media.durationSecs > 0 ? media.durationSecs : 0;
  const clampedPos = duration > 0 ? Math.min(duration, Math.max(0, livePositionSecs)) : 0;
  const progressPct = duration > 0 ? (clampedPos / duration) * 100 : 0;

  return (
    <div className="flex flex-col gap-2.5">
      <div className="grid grid-cols-[1.28fr_1fr] gap-2.5">
        {/* Left column: Rich Media / Clock Card + Live WASAPI Audio Mixer */}
        <div className="flex flex-col gap-2.5">
          {hasSession ? (
            <div
              className="relative flex flex-1 flex-col justify-between overflow-hidden rounded-[16px] p-3.5"
              style={{
                backgroundColor: "var(--island-surface)",
                backgroundImage: `radial-gradient(circle at 12% 18%, ${accentHex}2a, transparent 60%)`,
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div className="flex items-center gap-3.5">
                {media.artworkDataUrl ? (
                  <img
                    src={media.artworkDataUrl}
                    alt={media.album || media.title}
                    className="h-[62px] w-[62px] shrink-0 rounded-[12px] object-cover shadow-lg ring-1 ring-white/10"
                  />
                ) : (
                  <div
                    className="flex h-[62px] w-[62px] shrink-0 items-center justify-center rounded-[12px] shadow-md"
                    style={{
                      background: `linear-gradient(135deg, ${accentHex}cc, #251a38)`,
                    }}
                  >
                    <Disc3 className="h-7 w-7 text-white/90" strokeWidth={1.75} />
                  </div>
                )}

                <div className="min-w-0 flex-1">
                  <div
                    className="text-[10px] font-bold tracking-[0.08em] uppercase"
                    style={{ color: accentHex }}
                  >
                    {media.sourceApp || "MEDIA"}
                  </div>
                  <div className="mt-0.5 truncate text-[14.5px] font-bold tracking-[-0.02em] text-[var(--island-text-primary)]">
                    {media.title || "Unknown Track"}
                  </div>
                  <div className="truncate text-[11.5px] text-[var(--island-text-secondary)]">
                    {activeLyric ?? (media.artist || media.album || "System Media")}
                  </div>
                </div>
              </div>

              {/* Interactive Timeline Scrub Bar */}
              {duration > 0 && (
                <div className="mt-2 flex flex-col gap-1">
                  <div
                    role="slider"
                    aria-label="Track progress"
                    aria-valuemin={0}
                    aria-valuemax={Math.floor(duration)}
                    aria-valuenow={Math.floor(clampedPos)}
                    onClick={(e) => {
                      if (!media.canSeek || duration <= 0) return;
                      const rect = e.currentTarget.getBoundingClientRect();
                      const ratio = Math.max(
                        0,
                        Math.min(1, (e.clientX - rect.left) / rect.width)
                      );
                      onMediaCommand({
                        action: "seek",
                        positionSecs: Math.round(ratio * duration),
                      });
                    }}
                    className={`relative h-1.5 w-full overflow-hidden rounded-full bg-white/12 ${
                      media.canSeek ? "cursor-pointer" : "cursor-default"
                    }`}
                  >
                    <div
                      className="h-full rounded-full transition-[width] duration-200"
                      style={{
                        width: `${progressPct}%`,
                        backgroundColor: accentHex,
                      }}
                    />
                  </div>
                  <div className="font-mono-tabular flex justify-between text-[10px] text-[var(--island-text-muted)]">
                    <span>{formatClock(clampedPos)}</span>
                    <span>-{formatClock(Math.max(0, duration - clampedPos))}</span>
                  </div>
                </div>
              )}

              <div className="mt-1.5 flex items-center justify-center gap-3">
                <button
                  type="button"
                  disabled={!media.canPrevious}
                  onClick={() => onMediaCommand({ action: "previous" })}
                  className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)] disabled:cursor-default disabled:opacity-35"
                  aria-label="Previous track"
                >
                  <SkipBack className="h-3.5 w-3.5" strokeWidth={2} />
                </button>

                <button
                  type="button"
                  disabled={!media.canPlayPause}
                  onClick={() => onMediaCommand({ action: "togglePlayPause" })}
                  className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-full shadow-sm transition-transform active:scale-95 disabled:cursor-default disabled:opacity-40"
                  style={{
                    backgroundColor: "var(--island-play-bg)",
                    color: "var(--island-play-fg)",
                  }}
                  aria-label={isPlaying ? "Pause" : "Play"}
                >
                  {isPlaying ? (
                    <Pause className="h-3.5 w-3.5 fill-current" />
                  ) : (
                    <Play className="h-3.5 w-3.5 translate-x-[1px] fill-current" />
                  )}
                </button>

                <button
                  type="button"
                  disabled={!media.canNext}
                  onClick={() => onMediaCommand({ action: "next" })}
                  className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)] disabled:cursor-default disabled:opacity-35"
                  aria-label="Next track"
                >
                  <SkipForward className="h-3.5 w-3.5" strokeWidth={2} />
                </button>
              </div>
            </div>
          ) : (
            <div
              className="flex flex-1 flex-col justify-between rounded-[16px] p-4"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div>
                <div className="font-mono-tabular text-[26px] leading-none font-semibold tracking-[-0.03em] text-[var(--island-text-primary)]">
                  {telemetry.timeFull}
                </div>
                <div className="mt-1 text-[11.5px] text-[var(--island-text-secondary)]">
                  {telemetry.dateLabel} · No active media session
                </div>
              </div>

              <div className="mt-3 grid grid-cols-2 gap-2.5">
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

          {/* Live WASAPI Volume Slider + Output Switcher */}
          <div
            className="relative flex h-10 items-center gap-2.5 rounded-[12px] px-3"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            <button
              type="button"
              onClick={onToggleMute}
              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] transition-colors hover:text-[var(--island-text-primary)]"
              title={audio.muted ? "Unmute" : "Mute"}
            >
              {audio.muted || audio.volumePercent === 0 ? (
                <VolumeX className="h-4 w-4 text-[var(--island-danger)]" strokeWidth={1.85} />
              ) : (
                <Volume2 className="h-4 w-4" strokeWidth={1.85} />
              )}
            </button>

            <input
              type="range"
              min={0}
              max={100}
              value={audio.muted ? 0 : audio.volumePercent}
              onChange={(e) => onSetVolume(Number(e.target.value))}
              aria-label="Master Volume"
              className="h-1 flex-1 cursor-pointer accent-[var(--island-text-primary)]"
            />

            <span className="font-mono-tabular w-6 text-right text-[11px] text-[var(--island-text-secondary)]">
              {audio.muted ? 0 : audio.volumePercent}
            </span>

            <div className="relative">
              <button
                type="button"
                onClick={() => setDeviceMenuOpen((v) => !v)}
                className="flex h-6 max-w-[116px] cursor-pointer items-center gap-1 rounded-[7px] px-2 text-[11px] font-medium text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
                style={{
                  backgroundColor: "var(--island-surface-active)",
                  border: "1px solid var(--island-hairline)",
                }}
              >
                <span className="truncate">{audio.defaultDeviceName || "Speakers"}</span>
                <ChevronDown className="h-3 w-3 shrink-0 opacity-70" strokeWidth={2} />
              </button>

              {deviceMenuOpen && audio.devices.length > 0 && (
                <div
                  className="absolute right-0 bottom-8 z-30 min-w-[185px] overflow-hidden rounded-[12px] p-1 shadow-xl"
                  style={{
                    backgroundColor: "var(--island-shell)",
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
                      className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[11.5px] transition-colors hover:bg-[var(--island-surface-hover)]"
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

        {/* Right column: Symmetrical 2x4 Quick Action Tool Grid */}
        <div className="grid grid-cols-2 gap-2">
          {QUICK_ACTIONS.map(({ id, label, Icon, phase }) => (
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
              className="flex h-[46px] cursor-pointer items-center gap-2.5 rounded-[12px] px-3 text-left transition-colors duration-150 hover:bg-[var(--island-surface-hover)] active:scale-[0.98]"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <Icon
                className="h-[15px] w-[15px] shrink-0 text-[var(--island-text-secondary)]"
                strokeWidth={1.75}
              />
              <span className="truncate text-[12px] font-medium text-[var(--island-text-primary)]">
                {label}
              </span>
            </button>
          ))}
        </div>
      </div>

      {/* Bottom Live Quick App Launcher Dock (Native Win32 Icons) */}
      <div
        className="flex h-12 items-center gap-2 overflow-x-auto rounded-[14px] px-2.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        {pinnedApps.map((app) => (
          <button
            key={app.id}
            type="button"
            onClick={() => onLaunchApp(app.targetPath)}
            onContextMenu={(e) => {
              e.preventDefault();
              onRemoveApp(app.id);
            }}
            title={`${app.name} (Right-click to unpin)`}
            className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[9px] transition-transform duration-150 hover:scale-110 hover:bg-[var(--island-surface-hover)] active:scale-95"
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
          className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[9px] border border-dashed border-[var(--island-hairline)] text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
          title="Pin an application (.exe / .lnk)"
        >
          <Plus className="h-4 w-4" strokeWidth={1.75} />
        </button>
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
