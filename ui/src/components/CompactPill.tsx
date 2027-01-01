import {
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  BatteryCharging,
  BatteryMedium,
  BatteryWarning,
  BellRing,
  Bluetooth,
  Bot,
  CalendarClock,
  Camera,
  CaseUpper,
  Coffee,
  Disc3,
  ExternalLink,
  Globe,
  Headphones,
  Inbox,
  Mic,
  MicOff,
  Pause,
  Play,
  ShieldCheck,
  Square,
  Usb,
  Volume2,
  VolumeX,
  Zap,
} from "lucide-react";
import { memo, useEffect, useRef, useState } from "react";
import type {
  Activity,
  CharacterStyle,
  MediaSnapshot,
  StatusHudEvent,
  SystemTelemetry,
  VolumeHudEvent,
  WeatherSnapshot,
} from "../types";
import { PillCharacter } from "./PillCharacter";

interface CompactPillProps {
  activity: Activity;
  media: MediaSnapshot;
  telemetry: SystemTelemetry;
  weather: WeatherSnapshot | null;
  volumeHud: VolumeHudEvent | null;
  statusHud?: StatusHudEvent | null;
  audioPeakRef: React.RefObject<number>;
  micMuted: boolean;
  keepAwakeActive?: boolean;
  useFahrenheit: boolean;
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
  onOpenMeetingUrl?: (url: string) => void;
}

function formatPillTemp(tempC: number, useFahrenheit: boolean): string {
  const val = useFahrenheit ? (tempC * 9) / 5 + 32 : tempC;
  return `${Math.round(val)}°`;
}

/** Gently scrolls overflowing song titles or synced lyrics inside the compact pill. */
function PillMarquee({
  text,
  active,
  layoutKey,
}: {
  text: string;
  active: boolean;
  layoutKey?: string;
}) {
  const boxRef = useRef<HTMLDivElement | null>(null);
  const textRef = useRef<HTMLSpanElement | null>(null);
  const [overflowPx, setOverflowPx] = useState(0);

  useEffect(() => {
    const box = boxRef.current;
    const span = textRef.current;
    if (!box || !span) return;
    const extra = Math.ceil(span.scrollWidth - box.clientWidth);
    setOverflowPx(extra > 4 ? extra + 8 : 0);
  }, [text, layoutKey]);

  const animate = active && overflowPx > 0;
  const durSecs = Math.max(6, Math.min(18, 4.5 + overflowPx / 18));

  return (
    <div
      ref={boxRef}
      className={`min-w-0 flex-1 overflow-hidden text-[12px] font-semibold tracking-[-0.01em] text-[var(--island-text-primary)] ${
        overflowPx > 0 ? "pill-fade-mask" : ""
      }`}
    >
      <span
        ref={textRef}
        className={animate ? "pill-marquee-anim" : "block truncate"}
        style={
          animate
            ? ({
                "--marquee-dist": `-${overflowPx}px`,
                "--marquee-dur": `${durSecs.toFixed(1)}s`,
              } as React.CSSProperties)
            : undefined
        }
      >
        {text}
      </span>
    </div>
  );
}

/** 4-bar compact pill equalizer driven directly by real WASAPI audio peaks (zero React re-renders). */
function LiveEqBars({
  audioPeakRef,
  accentHex,
  active,
}: {
  audioPeakRef: React.RefObject<number>;
  accentHex: string;
  active: boolean;
}) {
  const barRefs = useRef<Array<HTMLSpanElement | null>>([null, null, null, null]);

  useEffect(() => {
    const setStatic = (scale: number) => {
      for (const el of barRefs.current) {
        if (el) el.style.transform = `scaleY(${scale.toFixed(2)})`;
      }
    };

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!active || reducedMotion) {
      setStatic(active ? 0.6 : 0.25);
      return;
    }

    let rafId = 0;
    let lastDraw = 0;
    let smoothPeak = 0.2;
    const weights = [0.78, 1.0, 0.88, 0.68];
    const speeds = [0.0085, 0.0112, 0.0094, 0.0076];
    const offsets = [0.4, 1.7, 3.1, 4.6];

    const frame = (now: number) => {
      if (now - lastDraw >= 42) {
        lastDraw = now;
        const rawPeak = Math.max(0, Math.min(1, audioPeakRef.current ?? 0));
        // Blend fast attack & gentle release so real beats pop without jittering.
        const alpha = rawPeak > smoothPeak ? 0.55 : 0.22;
        smoothPeak += (rawPeak - smoothPeak) * alpha;
        const energy = smoothPeak > 0.012 ? Math.min(1, smoothPeak * 1.45) : 0;

        for (let i = 0; i < 4; i++) {
          const el = barRefs.current[i];
          if (!el) continue;
          const wave = 0.5 + 0.5 * Math.sin(now * speeds[i] + offsets[i]);
          const h = energy > 0 ? 0.22 + energy * weights[i] * (0.45 + 0.55 * wave) : 0.22;
          el.style.transform = `scaleY(${Math.min(1, h).toFixed(3)})`;
        }
      }
      rafId = requestAnimationFrame(frame);
    };

    rafId = requestAnimationFrame(frame);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, [active, audioPeakRef]);

  return (
    <div className="flex h-3.5 items-end gap-[2px]" aria-hidden="true">
      {[0, 1, 2, 3].map((idx) => (
        <span
          key={idx}
          ref={(el) => {
            barRefs.current[idx] = el;
          }}
          className="h-3 w-[2.5px] rounded-full"
          style={{
            backgroundColor: accentHex,
            transformOrigin: "bottom center",
            transform: "scaleY(0.25)",
          }}
        />
      ))}
    </div>
  );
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
  volumeHud,
  statusHud = null,
  audioPeakRef,
  micMuted,
  keepAwakeActive = false,
  useFahrenheit,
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
  onOpenMeetingUrl,
}: CompactPillProps) {
  const shiftStyle: React.CSSProperties = {
    transform: `translate3d(${pixelShift.x}px, ${pixelShift.y}px, 0)`,
    opacity: oledDimmed ? 0.34 : 1,
    transition: "transform 900ms ease-in-out, opacity 500ms ease-out",
  };

  const renderPillContent = () => {
    // -2. Transient Hardware / Scroll-Wheel Volume HUD
    if (volumeHud) {
      const pct = volumeHud.muted ? 0 : Math.max(0, Math.min(100, volumeHud.volumePercent));
      const isMuted = volumeHud.muted || pct === 0;
      return (
        <div
          key="pill-volume-hud"
          className="pill-swap-enter flex h-full w-full items-center gap-2.5 px-4"
        >
        {isMuted ? (
          <VolumeX
            className="h-3.5 w-3.5 shrink-0"
            style={{ color: "var(--island-danger)" }}
            strokeWidth={2.1}
          />
        ) : (
          <Volume2
            className="h-3.5 w-3.5 shrink-0"
            style={{ color: accentHex }}
            strokeWidth={2.1}
          />
        )}
        <div
          className="relative h-[5px] flex-1 overflow-hidden rounded-full"
          style={{ backgroundColor: "var(--island-track)" }}
        >
          <div
            className="h-full rounded-full transition-[width] duration-90 ease-out"
            style={{
              width: `${pct}%`,
              backgroundColor: isMuted ? "var(--island-danger)" : accentHex,
            }}
          />
        </div>
        <span className="font-mono-tabular w-9 text-right text-[11.5px] font-semibold text-[var(--island-text-primary)]">
          {isMuted ? "Mute" : `${pct}%`}
        </span>
      </div>
    );
  }

  // -1.5. Transient Status Micro-HUD (Power/Battery, USB, Audio Switch, Keep Awake, Caps, KB, Mic, BT)
  if (statusHud) {
    const isBt = statusHud.kind === "bluetooth";
    const isKb = statusHud.kind === "keyboard";
    const isMic = statusHud.kind === "micMute";
    const isAudio = statusHud.kind === "audio";
    const isAwake = statusHud.kind === "awake";
    const isPower = statusHud.kind === "power";
    const isUsb = statusHud.kind === "usb";
    const isLowBattery = isPower && !statusHud.active && statusHud.label === "Low Battery";

    const badgeBg =
      isBt || isKb || isAudio
        ? "var(--island-badge-info-bg)"
        : isUsb
          ? statusHud.active
            ? "var(--island-badge-info-bg)"
            : "var(--island-surface-active)"
          : isPower
            ? statusHud.active
              ? "var(--island-badge-ok-bg)"
              : isLowBattery
                ? "var(--island-badge-danger-bg)"
                : "var(--island-badge-warn-bg)"
            : isMic
              ? statusHud.active
                ? "var(--island-badge-danger-bg)"
                : "var(--island-badge-ok-bg)"
              : isAwake
                ? statusHud.active
                  ? "var(--island-badge-warn-bg)"
                  : "var(--island-surface-active)"
                : statusHud.active
                  ? "var(--island-badge-warn-bg)"
                  : "var(--island-surface-active)";
    const badgeFg =
      isBt || isKb || isAudio
        ? "var(--island-accent-sky)"
        : isUsb
          ? statusHud.active
            ? "var(--island-accent-sky)"
            : "var(--island-text-secondary)"
          : isPower
            ? statusHud.active
              ? "var(--island-ok)"
              : isLowBattery
                ? "var(--island-danger)"
                : "var(--island-warn)"
            : isMic
              ? statusHud.active
                ? "var(--island-danger)"
                : "var(--island-ok)"
              : isAwake
                ? statusHud.active
                  ? "var(--island-warn)"
                  : "var(--island-text-secondary)"
                : statusHud.active
                  ? "var(--island-warn)"
                  : "var(--island-text-secondary)";

    return (
      <div
        key={`pill-status-${statusHud.kind}-${statusHud.detail}`}
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{ backgroundColor: badgeBg, color: badgeFg }}
          >
            {isPower ? (
              statusHud.active ? (
                <Zap className="h-3 w-3" strokeWidth={2.2} />
              ) : isLowBattery ? (
                <BatteryWarning className="h-3 w-3" strokeWidth={2.2} />
              ) : (
                <BatteryMedium className="h-3 w-3" strokeWidth={2.2} />
              )
            ) : isUsb ? (
              <Usb className="h-3 w-3" strokeWidth={2.2} />
            ) : isAudio ? (
              <Headphones className="h-3 w-3" strokeWidth={2.2} />
            ) : isAwake ? (
              <Coffee className="h-3 w-3" strokeWidth={2.2} />
            ) : isBt ? (
              <Bluetooth className="h-3 w-3" strokeWidth={2.2} />
            ) : isKb ? (
              <Globe className="h-3 w-3" strokeWidth={2.2} />
            ) : isMic ? (
              statusHud.active ? (
                <MicOff className="h-3 w-3" strokeWidth={2.2} />
              ) : (
                <Mic className="h-3 w-3" strokeWidth={2.2} />
              )
            ) : (
              <CaseUpper className="h-3 w-3" strokeWidth={2.2} />
            )}
          </span>
          <span className="truncate text-[12px] font-semibold text-[var(--island-text-primary)]">
            {statusHud.label}
          </span>
        </div>
        <span
          className="font-mono-tabular max-w-[138px] shrink-0 truncate rounded-full px-2 py-[1px] text-[10.5px] font-bold"
          style={{ backgroundColor: badgeBg, color: badgeFg }}
        >
          {statusHud.detail}
        </span>
      </div>
    );
  }

  // -1. Live Screen Recording HUD (highest priority)
  if (activity.kind === "screenRecording") {
    return (
      <div
        key="pill-recording"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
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

  // 0.75. Upcoming or In-Progress Calendar Meeting Countdown (optional .ics feed)
  if (activity.kind === "meeting") {
    const urgent = activity.inProgress || activity.startsInMins <= 5;
    return (
      <div
        key="pill-meeting"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2 px-3.5"
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: urgent
                ? "var(--island-badge-ok-bg)"
                : "var(--island-badge-info-bg)",
              color: urgent ? "var(--island-ok)" : "var(--island-accent-sky)",
            }}
          >
            <CalendarClock className="h-3 w-3" strokeWidth={2.2} />
          </span>
          <span className="truncate text-[12px] font-semibold text-[var(--island-text-primary)]">
            {activity.title}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <span
            className="font-mono-tabular rounded-full px-2 py-[1px] text-[10.5px] font-bold"
            style={{
              backgroundColor: urgent
                ? "var(--island-badge-ok-bg)"
                : "var(--island-surface-active)",
              color: urgent ? "var(--island-ok)" : "var(--island-text-secondary)",
            }}
          >
            {activity.inProgress ? "Now" : `in ${activity.startsInMins}m`}
          </span>
          {activity.joinUrl && onOpenMeetingUrl && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onOpenMeetingUrl(activity.joinUrl!);
              }}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-0.5 rounded-full px-2 py-0.5 text-[10px] font-bold text-white transition-opacity hover:opacity-90"
              style={{ backgroundColor: "var(--island-ok)" }}
              aria-label={`Join ${activity.title}`}
            >
              <ExternalLink className="h-2.5 w-2.5" strokeWidth={2.3} />
              Join
            </button>
          )}
        </div>
      </div>
    );
  }

  // 1. Live Download progress
  if (activity.kind === "download") {
    return (
      <div
        key="pill-download"
        className="pill-swap-enter flex h-full w-full items-center justify-between gap-2.5 px-3.5"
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
          <PillMarquee
            text={labelText}
            active={isPlaying && !paused && !oledDimmed}
            layoutKey={`${keepAwakeActive}-${micMuted}`}
          />
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {keepAwakeActive && (
            <span
              className="flex h-4.5 w-4.5 items-center justify-center rounded-full"
              style={{
                backgroundColor: "var(--island-badge-warn-bg)",
                color: "var(--island-warn)",
              }}
              title="Keep Awake active"
            >
              <Coffee className="h-2.5 w-2.5" strokeWidth={2.3} />
            </span>
          )}
          {micMuted && (
            <span
              className="flex h-4.5 w-4.5 items-center justify-center rounded-full"
              style={{
                backgroundColor: "var(--island-badge-danger-bg)",
                color: "var(--island-danger)",
              }}
              title="Microphone muted"
            >
              <MicOff className="h-2.5 w-2.5" strokeWidth={2.3} />
            </span>
          )}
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
          <LiveEqBars
            audioPeakRef={audioPeakRef}
            accentHex={accentHex}
            active={isPlaying && !paused}
          />
        </div>
      </div>
    );
  }

  // 5. Idle / Time & Charge (+ optional VPN badge or Cat companion)
  return (
    <div
      key="pill-idle"
      className="pill-swap-enter flex h-full w-full items-center justify-between gap-3 px-4"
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
            {formatPillTemp(weather.tempC, useFahrenheit)}
          </span>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-2 whitespace-nowrap text-[11px] text-[var(--island-text-secondary)]">
        {keepAwakeActive && (
          <span
            className="inline-flex items-center gap-0.5 rounded-full px-1.5 py-[1px] text-[10px] font-bold"
            style={{
              backgroundColor: "var(--island-badge-warn-bg)",
              color: "var(--island-warn)",
            }}
            title="Keep Awake active (display & PC sleep prevented)"
          >
            <Coffee className="h-2.5 w-2.5" strokeWidth={2.3} />
          </span>
        )}
        {micMuted && (
          <span
            className="inline-flex items-center gap-0.5 rounded-full px-1.5 py-[1px] text-[10px] font-bold"
            style={{
              backgroundColor: "var(--island-badge-danger-bg)",
              color: "var(--island-badge-danger-fg)",
            }}
            title="Microphone muted"
          >
            <MicOff className="h-2.5 w-2.5" strokeWidth={2.3} />
          </span>
        )}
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
  };

  return (
    <div
      className="h-full w-full"
      style={shiftStyle}
      data-oled-dimmed={oledDimmed ? "true" : "false"}
    >
      {renderPillContent()}
    </div>
  );
});
