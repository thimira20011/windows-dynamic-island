import {
  BatteryCharging,
  BatteryMedium,
  Cpu,
  Crop,
  Disc3,
  Eraser,
  MemoryStick,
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
} from "lucide-react";
import type { MediaCommand, MediaSnapshot, SystemTelemetry } from "../types";

interface HomeTabProps {
  media: MediaSnapshot;
  telemetry: SystemTelemetry;
  accentHex: string;
  onMediaCommand: (cmd: MediaCommand) => void;
  onNotice: (message: string) => void;
}

const QUICK_ACTIONS = [
  { id: "area", label: "Area", Icon: Crop, phase: "Phase 6" },
  { id: "fullscreen", label: "Full screen", Icon: Monitor, phase: "Phase 6" },
  { id: "ocr", label: "Screen text", Icon: ScanText, phase: "Phase 6" },
  { id: "qr", label: "QR code", Icon: QrCode, phase: "Phase 6" },
  { id: "color", label: "Color picker", Icon: Pipette, phase: "Phase 6" },
  { id: "plain", label: "Plain text", Icon: Eraser, phase: "Phase 4" },
  { id: "record", label: "Record screen", Icon: Video, phase: "Phase 6" },
  { id: "command", label: "Command", Icon: Search, phase: "Phase 7" },
] as const;

export function HomeTab({
  media,
  telemetry,
  accentHex,
  onMediaCommand,
  onNotice,
}: HomeTabProps) {
  const isPlaying = media.status === "playing";
  const hasSession =
    (media.status === "playing" || media.status === "paused") &&
    (media.title.length > 0 || media.artist.length > 0);

  return (
    <div className="flex flex-col gap-2.5">
      <div className="grid grid-cols-[1.28fr_1fr] gap-2.5">
        {/* Left column: Rich Media / Telemetry Card + System Strip */}
        <div className="flex flex-col gap-2.5">
          {hasSession ? (
            <div
              className="relative flex flex-1 flex-col justify-between overflow-hidden rounded-[16px] p-3.5"
              style={{
                backgroundColor: "var(--island-surface)",
                backgroundImage: `radial-gradient(circle at 12% 18%, ${accentHex}2a, transparent 58%)`,
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div className="flex items-center gap-3.5">
                {media.artworkDataUrl ? (
                  <img
                    src={media.artworkDataUrl}
                    alt={media.album || media.title}
                    className="h-[68px] w-[68px] shrink-0 rounded-[13px] object-cover shadow-lg ring-1 ring-white/10"
                  />
                ) : (
                  <div
                    className="flex h-[68px] w-[68px] shrink-0 items-center justify-center rounded-[13px] shadow-md"
                    style={{
                      background: `linear-gradient(135deg, ${accentHex}cc, #2b1d3d)`,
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
                  <div className="mt-0.5 truncate text-[15px] font-bold tracking-[-0.02em] text-[var(--island-text-primary)]">
                    {media.title || "Unknown Track"}
                  </div>
                  <div className="truncate text-[12px] text-[var(--island-text-secondary)]">
                    {media.artist || media.album || "System Media"}
                  </div>
                </div>
              </div>

              <div className="mt-3 flex items-center justify-center gap-3">
                <button
                  type="button"
                  disabled={!media.canPrevious}
                  onClick={() => onMediaCommand("previous")}
                  className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-opacity hover:bg-[var(--island-surface-hover)] disabled:cursor-default disabled:opacity-35"
                  aria-label="Previous track"
                >
                  <SkipBack className="h-4 w-4" strokeWidth={2} />
                </button>

                <button
                  type="button"
                  disabled={!media.canPlayPause}
                  onClick={() => onMediaCommand("togglePlayPause")}
                  className="flex h-10 w-10 cursor-pointer items-center justify-center rounded-full shadow-sm transition-transform active:scale-95 disabled:cursor-default disabled:opacity-40"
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
                  onClick={() => onMediaCommand("next")}
                  className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-primary)] transition-opacity hover:bg-[var(--island-surface-hover)] disabled:cursor-default disabled:opacity-35"
                  aria-label="Next track"
                >
                  <SkipForward className="h-4 w-4" strokeWidth={2} />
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
                <div className="font-mono-tabular text-[28px] leading-none font-semibold tracking-[-0.03em] text-[var(--island-text-primary)]">
                  {telemetry.timeFull}
                </div>
                <div className="mt-1.5 text-[12px] text-[var(--island-text-secondary)]">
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

          {/* System Telemetry / Audio Strip */}
          <div
            className="flex h-10 items-center justify-between rounded-[12px] px-3 text-[11.5px]"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            <div className="font-mono-tabular flex items-center gap-3 text-[var(--island-text-secondary)]">
              <span className="inline-flex items-center gap-1.5">
                <Cpu className="h-3.5 w-3.5 text-sky-400" strokeWidth={1.75} />
                {Math.round(telemetry.cpuPercent)}%
              </span>
              <span className="inline-flex items-center gap-1.5">
                <MemoryStick className="h-3.5 w-3.5 text-violet-400" strokeWidth={1.75} />
                {telemetry.ramUsedGb.toFixed(1)} GB
              </span>
            </div>

            {telemetry.batteryPercent !== null ? (
              <span className="font-mono-tabular inline-flex items-center gap-1.5 text-[var(--island-text-primary)]">
                {telemetry.isCharging ? (
                  <BatteryCharging
                    className="h-3.5 w-3.5 text-[var(--island-ok)]"
                    strokeWidth={1.8}
                  />
                ) : (
                  <BatteryMedium className="h-3.5 w-3.5" strokeWidth={1.8} />
                )}
                {telemetry.batteryPercent}%
              </span>
            ) : (
              <span className="text-[11px] text-[var(--island-text-muted)]">AC Power</span>
            )}
          </div>
        </div>

        {/* Right column: Symmetrical 2x4 Quick Action Tool Grid */}
        <div className="grid grid-cols-2 gap-2">
          {QUICK_ACTIONS.map(({ id, label, Icon, phase }) => (
            <button
              key={id}
              type="button"
              onClick={() => onNotice(`${label} unlocks in ${phase}`)}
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

      {/* Bottom Quick App Dock strip */}
      <div
        className="flex h-12 items-center justify-between rounded-[14px] px-3"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => onNotice("Quick App Launcher Dock arrives in Phase 3")}
            className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[9px] border border-dashed border-[var(--island-hairline)] text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
            title="Pin an app"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
          </button>
          <span className="text-[11.5px] text-[var(--island-text-muted)]">
            Pinned Quick App Dock · Phase 3
          </span>
        </div>
        <span className="font-mono-tabular text-[11px] text-[var(--island-text-muted)]">
          v0.2 · Phase 1
        </span>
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
