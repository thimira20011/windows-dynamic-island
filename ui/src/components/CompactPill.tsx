import {
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  BatteryCharging,
  BatteryMedium,
  BellRing,
  Bot,
  Camera,
  Disc3,
  Inbox,
  Mic,
  Pause,
  Play,
  ShieldCheck,
  Square,
} from "lucide-react";
import { memo } from "react";
import type {
  Activity,
  CharacterStyle,
  MediaSnapshot,
  SystemTelemetry,
  WeatherSnapshot,
} from "../types";
import { PillCharacter } from "./PillCharacter";

interface CompactPillProps {
  activity: Activity;
  media: MediaSnapshot;
  telemetry: SystemTelemetry;
  weather: WeatherSnapshot | null;
  character: CharacterStyle;
  accentHex: string;
  hovered: boolean;
  activeLyric: string | null;
  shelfCount: number;
  showNetworkSpeed: boolean;
  oledDimmed: boolean;
  paused?: boolean;
  pixelShift: { x: number; y: number };
  onStopRecording: () => void;
  onTogglePlayPause?: () => void;
}

function formatPillClock(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
}

function formatCompactNet(bps: number): string {
  if (bps >= 1024 * 1024 * 1024) return `${(bps / (1024 * 1024 * 1024)).toFixed(1)}G`;
  if (bps >= 10 * 1024 * 1024) return `${Math.round(bps / (1024 * 1024))}M`;
  if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(1)}M`;
  if (bps >= 1024) return `${Math.round(bps / 1024)}K`;
  return bps > 0 ? `${bps}B` : "0K";
}

export const CompactPill = memo(function CompactPill({
  activity,
  media,
  telemetry,
  weather,
  character,
  accentHex,
  hovered,
  activeLyric,
  shelfCount,
  showNetworkSpeed,
  oledDimmed,
  paused = false,
  pixelShift,
  onStopRecording,
  onTogglePlayPause,
}: CompactPillProps) {
  const shiftStyle: React.CSSProperties = {
    transform: `translate3d(${pixelShift.x}px, ${pixelShift.y}px, 0)`,
    opacity: oledDimmed ? 0.36 : 1,
    transition: "transform 900ms ease-in-out, opacity 500ms ease-out",
  };

  // -1. Live Screen Recording HUD (highest priority)
  if (activity.kind === "screenRecording") {
    return (
      <div
        key="pill-recording"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex items-center gap-2">
          <span
            className="h-2.5 w-2.5 animate-pulse rounded-full"
            style={{
              backgroundColor: "var(--island-danger)",
              boxShadow: "0 0 8px var(--island-danger)",
            }}
          />
          <span
            className="font-mono-tabular text-[12.5px] font-bold"
            style={{ color: "var(--island-badge-danger-fg)" }}
          >
            {formatPillClock(activity.elapsedSecs)}
          </span>
          <span
            className="rounded px-1.5 py-[1px] text-[10.5px] font-bold"
            style={{
              backgroundColor: "var(--island-surface-active)",
              color: "var(--island-text-primary)",
            }}
          >
            {activity.format}
          </span>
        </div>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onStopRecording();
          }}
          className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2.5 py-0.5 text-[10.5px] font-bold transition-opacity hover:opacity-85"
          style={{
            backgroundColor: "var(--island-badge-danger-bg)",
            border: "1px solid var(--island-badge-danger-border)",
            color: "var(--island-badge-danger-fg)",
          }}
          aria-label="Stop screen recording"
        >
          <Square className="h-2.5 w-2.5 fill-current" />
          Stop
        </button>
      </div>
    );
  }

  // 0. Timer / Reminder Alert (highest interactive urgency)
  if (activity.kind === "timerAlert") {
    return (
      <div
        key="pill-alert"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: "var(--island-badge-warn-bg)",
              color: "var(--island-warn)",
            }}
          >
            <BellRing className="h-3 w-3" strokeWidth={2.2} />
          </span>
          <span
            className="truncate text-[12px] font-semibold"
            style={{ color: "var(--island-badge-warn-fg)" }}
          >
            {activity.label}
          </span>
        </div>
        <span
          className="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-semibold"
          style={{
            backgroundColor: "var(--island-badge-warn-bg)",
            color: "var(--island-badge-warn-fg)",
          }}
        >
          Due
        </span>
      </div>
    );
  }

  // 0.5. Active Pomodoro Countdown Ring
  if (activity.kind === "timerRunning") {
    const r = 6.5;
    const circ = 2 * Math.PI * r;
    const frac =
      activity.totalSecs > 0
        ? Math.max(0, Math.min(1, activity.remainingSecs / activity.totalSecs))
        : 0;
    return (
      <div
        key="pill-timer"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex items-center gap-2">
          <svg width="16" height="16" viewBox="0 0 16 16" className="-rotate-90 shrink-0">
            <circle
              cx="8"
              cy="8"
              r={r}
              fill="none"
              stroke="var(--island-track)"
              strokeWidth="2"
            />
            <circle
              cx="8"
              cy="8"
              r={r}
              fill="none"
              stroke="var(--island-warn)"
              strokeWidth="2"
              strokeLinecap="round"
              strokeDasharray={circ}
              strokeDashoffset={circ * (1 - frac)}
            />
          </svg>
          <span
            className="font-mono-tabular text-[12.5px] font-bold"
            style={{ color: "var(--island-badge-warn-fg)" }}
          >
            {formatPillClock(activity.remainingSecs)}
          </span>
        </div>
        <span className="font-mono-tabular text-[11px] text-[var(--island-text-secondary)]">
          Focus · {telemetry.timeShort}
        </span>
      </div>
    );
  }

  // 1. Live Download progress
  if (activity.kind === "download") {
    return (
      <div
        key="pill-download"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: "var(--island-badge-info-bg)",
              color: "var(--island-accent-sky)",
            }}
          >
            <ArrowDownToLine className="h-3 w-3" strokeWidth={2.2} />
          </span>
          <span className="truncate text-[12px] font-semibold text-[var(--island-text-primary)]">
            {activity.fileName}
          </span>
        </div>
        <span className="font-mono-tabular shrink-0 text-[11px] text-[var(--island-text-secondary)]">
          {activity.sizeLabel}
          {activity.speedMbps > 0.1 ? ` · ${activity.speedMbps.toFixed(1)} MB/s` : ""}
        </span>
      </div>
    );
  }

  // 2. AI Coding Agent activity (Claude Code / Codex)
  if (activity.kind === "agentAttention") {
    return (
      <div
        key="pill-agent"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: activity.waitingApproval
                ? "var(--island-badge-warn-bg)"
                : "var(--island-badge-ok-bg)",
              color: activity.waitingApproval ? "var(--island-warn)" : "var(--island-ok)",
            }}
          >
            <Bot className="h-3.5 w-3.5" strokeWidth={2} />
          </span>
          <span className="truncate text-[12px] font-semibold text-[var(--island-text-primary)]">
            {activity.agentName}
          </span>
        </div>
        <span
          className="truncate text-[11px] font-medium"
          style={{
            color: activity.waitingApproval
              ? "var(--island-badge-warn-fg)"
              : "var(--island-text-secondary)",
          }}
        >
          {activity.summary}
        </span>
      </div>
    );
  }

  // 3. Microphone / Camera active privacy indicator
  if (activity.kind === "privacy") {
    const isCam = activity.source === "camera";
    const isBoth = activity.source === "both";
    return (
      <div
        key="pill-privacy"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: isCam
                ? "var(--island-badge-ok-bg)"
                : "color-mix(in srgb, var(--island-accent-orange) 18%, transparent)",
              color: isCam ? "var(--island-ok)" : "var(--island-accent-orange)",
            }}
          >
            {isCam ? (
              <Camera className="h-3 w-3" strokeWidth={2.2} />
            ) : (
              <Mic className="h-3 w-3" strokeWidth={2.2} />
            )}
          </span>
          <span className="truncate text-[12px] font-semibold text-[var(--island-text-primary)]">
            {activity.appName}
          </span>
        </div>
        <span className="text-[11px] font-medium text-[var(--island-text-secondary)]">
          {isBoth ? "Mic & Cam" : isCam ? "Camera on" : "Mic live"}
        </span>
      </div>
    );
  }

  // 4. Music playing (with optional synced lyric line + quick hover pause toggle)
  const isPlaying = media.status === "playing";
  const hasMedia = isPlaying && (media.title.length > 0 || media.artist.length > 0);
  if (hasMedia) {
    const labelText = activeLyric ?? (media.title || media.artist);
    return (
      <div
        key="pill-media"
        className="pill-swap-enter group flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {media.artworkDataUrl ? (
            <img
              src={media.artworkDataUrl}
              alt=""
              className="h-5 w-5 shrink-0 rounded-[5px] object-cover"
              style={{ border: "1px solid var(--island-hairline)" }}
            />
          ) : (
            <div
              className="flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px]"
              style={{ backgroundColor: `${accentHex}26`, color: accentHex }}
            >
              <Disc3 className="h-3.5 w-3.5" strokeWidth={2} />
            </div>
          )}
          <span
            className={`min-w-0 flex-1 truncate text-[12px] font-semibold tracking-[-0.01em] text-[var(--island-text-primary)] ${
              labelText.length > 22 ? "pill-fade-mask" : ""
            }`}
          >
            {labelText}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {media.canPlayPause && onTogglePlayPause && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onTogglePlayPause();
              }}
              className="island-focus-ring flex h-5 w-5 cursor-pointer items-center justify-center rounded-full opacity-0 transition-opacity duration-150 group-hover:opacity-100 hover:bg-[var(--island-surface-hover)]"
              style={{ color: "var(--island-text-primary)" }}
              title={isPlaying ? "Pause" : "Play"}
              aria-label={isPlaying ? "Pause playback" : "Resume playback"}
            >
              {isPlaying ? (
                <Pause className="h-3 w-3 fill-current" />
              ) : (
                <Play className="h-3 w-3 translate-x-[0.5px] fill-current" />
              )}
            </button>
          )}
          <span className="font-mono-tabular text-[11px] text-[var(--island-text-secondary)]">
            {telemetry.timeShort}
          </span>
          <div className="flex h-3.5 items-end gap-[2px]" aria-hidden="true">
            {[
              { dur: "620ms", delay: "0ms" },
              { dur: "780ms", delay: "140ms" },
              { dur: "540ms", delay: "260ms" },
              { dur: "710ms", delay: "90ms" },
            ].map((bar, idx) => (
              <span
                key={idx}
                className={paused ? "w-[2.5px] rounded-full" : "eq-bar-anim w-[2.5px] rounded-full"}
                style={
                  {
                    height: paused ? "7px" : "12px",
                    backgroundColor: accentHex,
                    "--eq-dur": bar.dur,
                    "--eq-delay": bar.delay,
                  } as React.CSSProperties
                }
              />
            ))}
          </div>
        </div>
      </div>
    );
  }

  // 5. Idle / Time & Charge (+ optional VPN badge or Cat companion)
  return (
    <div
      key="pill-idle"
      className="pill-swap-enter flex h-full w-full items-center justify-between gap-3 px-4"
      style={shiftStyle}
    >
      <div className="flex shrink-0 items-center gap-2 whitespace-nowrap">
        {character === "cat" ? (
          <PillCharacter isPlaying={false} hovered={hovered} paused={paused} />
        ) : activity.kind === "vpn" ? (
          <ShieldCheck className="h-3.5 w-3.5 text-[var(--island-ok)]" strokeWidth={2} />
        ) : (
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--island-ok)" }}
          />
        )}
        <span className="font-mono-tabular text-[12.5px] font-semibold tracking-[-0.02em] text-[var(--island-text-primary)]">
          {telemetry.timeShort}
        </span>
        {weather && !showNetworkSpeed && (
          <span className="font-mono-tabular text-[11px] text-[var(--island-text-secondary)]">
            {Math.round(weather.tempC)}°
          </span>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-2 whitespace-nowrap text-[11px] text-[var(--island-text-secondary)]">
        {showNetworkSpeed && (
          <span className="font-mono-tabular inline-flex items-center gap-1.5 text-[10.5px]">
            <span
              className="inline-flex items-center gap-0.5"
              style={{ color: "var(--island-accent-sky)" }}
            >
              <ArrowDown className="h-2.5 w-2.5" strokeWidth={2.4} />
              {formatCompactNet(telemetry.netDownBps)}
            </span>
            <span
              className="inline-flex items-center gap-0.5"
              style={{ color: "var(--island-accent-emerald)" }}
            >
              <ArrowUp className="h-2.5 w-2.5" strokeWidth={2.4} />
              {formatCompactNet(telemetry.netUpBps)}
            </span>
          </span>
        )}
        {shelfCount > 0 && (
          <span
            className="font-mono-tabular inline-flex items-center gap-1 rounded-full px-1.5 py-[1px] text-[10.5px] font-semibold text-[var(--island-text-primary)]"
            style={{ backgroundColor: "var(--island-surface-active)" }}
          >
            <Inbox className="h-2.5 w-2.5" strokeWidth={2.2} />
            {shelfCount}
          </span>
        )}
        {activity.kind === "vpn" && (
          <span
            className="rounded px-1.5 py-0.5 text-[10.5px] font-semibold"
            style={{
              backgroundColor: "var(--island-badge-ok-bg)",
              color: "var(--island-badge-ok-fg)",
            }}
          >
            VPN
          </span>
        )}
        {telemetry.batteryPercent !== null ? (
          <span className="font-mono-tabular inline-flex items-center gap-1">
            {telemetry.isCharging ? (
              <BatteryCharging
                className="h-3.5 w-3.5 text-[var(--island-ok)]"
                strokeWidth={1.85}
              />
            ) : (
              <BatteryMedium className="h-3.5 w-3.5" strokeWidth={1.85} />
            )}
            {telemetry.batteryPercent}%
          </span>
        ) : (
          <span className="font-mono-tabular">
            CPU {Math.round(telemetry.cpuPercent)}%
          </span>
        )}
      </div>
    </div>
  );
});
