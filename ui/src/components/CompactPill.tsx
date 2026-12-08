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
  ShieldCheck,
  Square,
} from "lucide-react";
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
  pixelShift: { x: number; y: number };
  onStopRecording: () => void;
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

export function CompactPill({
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
  pixelShift,
  onStopRecording,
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
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 animate-pulse rounded-full bg-rose-500 shadow-[0_0_8px_#f43f5e]" />
          <span className="font-mono-tabular text-[12.5px] font-bold text-rose-300">
            {formatPillClock(activity.elapsedSecs)}
          </span>
          <span className="rounded bg-white/10 px-1.5 py-[1px] text-[9.5px] font-bold text-white/80">
            {activity.format}
          </span>
        </div>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onStopRecording();
          }}
          className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-rose-500/25 px-2.5 py-0.5 text-[10.5px] font-bold text-rose-200 transition-colors hover:bg-rose-500/40"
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
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-amber-400/20 text-amber-400">
            <BellRing className="h-3 w-3" strokeWidth={2.2} />
          </span>
          <span className="truncate text-[12px] font-semibold text-amber-300">
            {activity.label}
          </span>
        </div>
        <span className="shrink-0 rounded-full bg-amber-400/18 px-2 py-0.5 text-[10px] font-semibold text-amber-300">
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
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex items-center gap-2">
          <svg width="16" height="16" viewBox="0 0 16 16" className="-rotate-90 shrink-0">
            <circle
              cx="8"
              cy="8"
              r={r}
              fill="none"
              stroke="rgba(255,255,255,0.16)"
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
          <span className="font-mono-tabular text-[12.5px] font-bold text-amber-300">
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
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-sky-500/20 text-sky-400">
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
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: activity.waitingApproval
                ? "rgba(251, 191, 36, 0.22)"
                : "rgba(52, 211, 153, 0.2)",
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
              ? "var(--island-warn)"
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
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: isCam
                ? "rgba(52, 211, 153, 0.2)"
                : "rgba(251, 146, 60, 0.22)",
              color: isCam ? "#34d399" : "#fb923c",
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

  // 4. Music playing (with optional synced lyric line)
  const isPlaying = media.status === "playing";
  const hasMedia = isPlaying && (media.title.length > 0 || media.artist.length > 0);
  if (hasMedia) {
    return (
      <div
        className="flex h-full w-full items-center justify-between gap-2.5 px-3.5"
        style={shiftStyle}
      >
        <div className="flex min-w-0 items-center gap-2">
          {media.artworkDataUrl ? (
            <img
              src={media.artworkDataUrl}
              alt=""
              className="h-5 w-5 shrink-0 rounded-[5px] object-cover ring-1 ring-white/15"
            />
          ) : (
            <div
              className="flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px]"
              style={{ backgroundColor: `${accentHex}28`, color: accentHex }}
            >
              <Disc3 className="h-3.5 w-3.5" strokeWidth={2} />
            </div>
          )}
          <span className="truncate text-[12px] font-semibold tracking-[-0.01em] text-[var(--island-text-primary)]">
            {activeLyric ?? (media.title || media.artist)}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-2">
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
                className="eq-bar-anim w-[2.5px] rounded-full"
                style={
                  {
                    height: "12px",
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
      className="flex h-full w-full items-center justify-between gap-3 px-4"
      style={shiftStyle}
    >
      <div className="flex shrink-0 items-center gap-2 whitespace-nowrap">
        {character === "cat" ? (
          <PillCharacter isPlaying={false} hovered={hovered} />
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
            <span className="inline-flex items-center gap-0.5 text-sky-400">
              <ArrowDown className="h-2.5 w-2.5" strokeWidth={2.4} />
              {formatCompactNet(telemetry.netDownBps)}
            </span>
            <span className="inline-flex items-center gap-0.5 text-emerald-400">
              <ArrowUp className="h-2.5 w-2.5" strokeWidth={2.4} />
              {formatCompactNet(telemetry.netUpBps)}
            </span>
          </span>
        )}
        {shelfCount > 0 && (
          <span
            className="font-mono-tabular inline-flex items-center gap-1 rounded-full px-1.5 py-[1px] text-[10px] font-semibold text-[var(--island-text-primary)]"
            style={{ backgroundColor: "var(--island-surface-active)" }}
          >
            <Inbox className="h-2.5 w-2.5" strokeWidth={2.2} />
            {shelfCount}
          </span>
        )}
        {activity.kind === "vpn" && (
          <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-400">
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
}
