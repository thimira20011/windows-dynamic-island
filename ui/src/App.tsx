import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CompactPill } from "./components/CompactPill";
import { HeaderNav } from "./components/HeaderNav";
import { HomeTab } from "./components/HomeTab";
import { LiquidWave } from "./components/LiquidWave";
import { SettingsTab } from "./components/SettingsTab";
import { UpcomingTab } from "./components/UpcomingTab";
import {
  getBootstrapState,
  isTauriRuntime,
  quitApp,
  sendMediaCommand,
  setHitRegion,
  setTypingFocus,
  subscribeIslandEvents,
  updateSettings,
} from "./lib/bridge";
import { buildTopNotchPath } from "./lib/notchGeometry";
import {
  DEFAULT_SETTINGS,
  type IslandSettings,
  type MediaCommand,
  type MediaSnapshot,
  type MonitorDescriptor,
  type SystemTelemetry,
  type TabId,
} from "./types";

const CANVAS_WIDTH = 840;
const HOVER_LEAVE_GRACE_MS = 180;

const COMPACT_IDLE_W = 216;
const COMPACT_MEDIA_W = 286;
const COMPACT_H = 38;
const EXPANDED_W = 676;
const EXPANDED_H = 342;

const EMPTY_MEDIA: MediaSnapshot = {
  title: "",
  artist: "",
  album: "",
  sourceApp: "",
  status: "none",
  canPlayPause: false,
  canNext: false,
  canPrevious: false,
  artworkDataUrl: null,
  accentHex: null,
};

const EMPTY_TELEMETRY: SystemTelemetry = {
  cpuPercent: 0,
  ramUsedGb: 0,
  ramTotalGb: 0,
  ramPercent: 0,
  batteryPercent: null,
  isCharging: false,
  timeShort: "00:00",
  timeFull: "00:00:00",
  dateLabel: "",
};

export function App() {
  const [settings, setSettings] = useState<IslandSettings>(DEFAULT_SETTINGS);
  const [media, setMedia] = useState<MediaSnapshot>(EMPTY_MEDIA);
  const [telemetry, setTelemetry] = useState<SystemTelemetry>(EMPTY_TELEMETRY);
  const [monitors, setMonitors] = useState<MonitorDescriptor[]>([]);
  const [hovered, setHovered] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [activeTab, setActiveTab] = useState<TabId>("home");
  const [notice, setNotice] = useState<string | null>(null);

  const leaveTimerRef = useRef<number | null>(null);
  const noticeTimerRef = useRef<number | null>(null);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => setNotice(null), 2200);
  }, []);

  // Apply theme & live album-art accent CSS variables cleanly to :root.
  const accentHex = useMemo(() => {
    if (media.accentHex && media.status === "playing") {
      return media.accentHex;
    }
    return settings.theme === "dark" ? "#e85d75" : "#d94660";
  }, [media.accentHex, media.status, settings.theme]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
    document.documentElement.style.setProperty("--island-accent-dynamic", accentHex);
  }, [settings.theme, accentHex]);

  // Bootstrap initial state & subscribe to Rust push events.
  useEffect(() => {
    let active = true;
    void getBootstrapState().then((data) => {
      if (!active) return;
      setSettings(data.settings);
      setMedia(data.media);
      setTelemetry(data.telemetry);
      setMonitors(data.monitors);
    });

    let cleanup: (() => void) | null = null;
    void subscribeIslandEvents({
      onHoverChange: (isOver) => {
        setHovered(isOver);
      },
      onMediaUpdate: (nextMedia) => setMedia(nextMedia),
      onTelemetryUpdate: (nextTelemetry) => setTelemetry(nextTelemetry),
      onSettingsUpdate: (nextSettings) => setSettings(nextSettings),
      onTrayAction: (action) => {
        if (action === "togglePin") {
          setPinned((prev) => !prev);
        } else if (action === "openSettings") {
          setPinned(true);
          setActiveTab("settings");
        }
      },
    }).then((unlisten) => {
      if (active) {
        cleanup = unlisten;
      } else {
        unlisten();
      }
    });

    return () => {
      active = false;
      cleanup?.();
    };
  }, []);

  // Hover-to-expand with short grace period when leaving, overridden by Pin.
  useEffect(() => {
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }

    if (pinned || hovered) {
      setExpanded(true);
    } else {
      leaveTimerRef.current = window.setTimeout(() => {
        setExpanded(false);
        setTypingFocus(false);
      }, HOVER_LEAVE_GRACE_MS);
    }

    return () => {
      if (leaveTimerRef.current !== null) {
        window.clearTimeout(leaveTimerRef.current);
      }
    };
  }, [hovered, pinned]);

  // Escape unpins & collapses cleanly.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setPinned(false);
        setHovered(false);
        setTypingFocus(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const hasActiveMedia =
    media.status === "playing" && (media.title.length > 0 || media.artist.length > 0);
  const scale = settings.scale;
  const shoulderRadius = expanded ? 18 : 13;
  const bottomRadius = expanded ? 24 : 18;

  const baseBodyW = expanded
    ? EXPANDED_W
    : hasActiveMedia
      ? COMPACT_MEDIA_W
      : COMPACT_IDLE_W;
  const baseBodyH = expanded ? EXPANDED_H : COMPACT_H;

  const scaledW = Math.round(baseBodyW * scale);
  const scaledH = Math.round(baseBodyH * scale);
  const totalSvgW = scaledW + shoulderRadius * 2;
  const waveActive = settings.liquidWaveEnabled && media.status === "playing";
  const waveH = waveActive ? (expanded ? 14 : 10) : 0;

  // Report live active bounding rectangle back to Rust Win32 hit-tester.
  useEffect(() => {
    const x = (CANVAS_WIDTH - totalSvgW) * 0.5;
    setHitRegion({
      x,
      y: 0,
      width: totalSvgW,
      height: scaledH + waveH,
    });
  }, [totalSvgW, scaledH, waveH]);

  const notchPath = useMemo(
    () => buildTopNotchPath(scaledW, scaledH, shoulderRadius, bottomRadius),
    [scaledW, scaledH, shoulderRadius, bottomRadius]
  );

  const handleSettingsChange = useCallback((next: IslandSettings) => {
    setSettings(next);
    void updateSettings(next);
  }, []);

  const handleMediaCommand = useCallback((cmd: MediaCommand) => {
    sendMediaCommand(cmd);
  }, []);

  const browserDevProps = isTauriRuntime()
    ? {}
    : {
        onMouseEnter: () => setHovered(true),
        onMouseLeave: () => setHovered(false),
      };

  return (
    <div className="flex h-full w-full items-start justify-center bg-transparent">
      <div
        {...browserDevProps}
        onFocusCapture={(e) => {
          if (
            e.target instanceof HTMLInputElement ||
            e.target instanceof HTMLTextAreaElement ||
            e.target instanceof HTMLSelectElement
          ) {
            setTypingFocus(true);
          }
        }}
        onBlurCapture={() => setTypingFocus(false)}
        className={`relative flex flex-col items-center ${
          expanded ? "island-spring" : "island-spring-closing"
        }`}
        style={{
          width: totalSvgW,
          height: scaledH + waveH,
          filter: "drop-shadow(0 12px 24px rgba(0, 0, 0, 0.36))",
        }}
      >
        {/* Flush y=0 Concave Shoulder Fillet Notch Silhouette */}
        <svg
          width={totalSvgW}
          height={scaledH}
          viewBox={`0 0 ${totalSvgW} ${scaledH}`}
          className="pointer-events-none absolute top-0 left-0 block"
          aria-hidden="true"
        >
          <path d={notchPath} fill="var(--island-shell)" />
          <path
            d={notchPath}
            fill="none"
            stroke="var(--island-hairline)"
            strokeWidth="1"
          />
        </svg>

        {/* Scaled Inner Content Layer */}
        <div
          className="relative z-10 overflow-hidden"
          style={{
            width: scaledW,
            height: scaledH,
          }}
        >
          <div
            style={{
              width: baseBodyW,
              height: baseBodyH,
              transform: `scale(${scale})`,
              transformOrigin: "top left",
            }}
          >
            {expanded ? (
              <div className="flex h-full w-full flex-col px-4 pt-3 pb-3.5">
                <HeaderNav
                  activeTab={activeTab}
                  pinned={pinned}
                  onSelectTab={setActiveTab}
                  onTogglePin={() => setPinned((p) => !p)}
                />

                <main className="flex-1 overflow-hidden">
                  {activeTab === "home" && (
                    <HomeTab
                      media={media}
                      telemetry={telemetry}
                      accentHex={accentHex}
                      onMediaCommand={handleMediaCommand}
                      onNotice={showNotice}
                    />
                  )}
                  {activeTab === "settings" && (
                    <SettingsTab
                      settings={settings}
                      monitors={monitors}
                      onChange={handleSettingsChange}
                      onQuit={quitApp}
                    />
                  )}
                  {activeTab !== "home" && activeTab !== "settings" && (
                    <UpcomingTab tab={activeTab} />
                  )}
                </main>

                {notice && (
                  <div
                    className="pointer-events-none absolute right-4 bottom-3 z-20 rounded-full px-3 py-1 text-[11px] font-medium shadow-md"
                    style={{
                      backgroundColor: "var(--island-surface-active)",
                      color: "var(--island-text-primary)",
                      border: "1px solid var(--island-hairline)",
                    }}
                  >
                    {notice}
                  </div>
                )}
              </div>
            ) : (
              <div
                onClick={() => setPinned(true)}
                className="h-full w-full cursor-pointer"
              >
                <CompactPill
                  media={media}
                  telemetry={telemetry}
                  character={settings.character}
                  accentHex={accentHex}
                  hovered={hovered}
                />
              </div>
            )}
          </div>
        </div>

        {/* Live Album-Tinted Audio-Reactive Bottom Liquid Wave */}
        {waveActive && (
          <div
            className="pointer-events-none relative z-10 -mt-[2px]"
            style={{ width: Math.max(40, scaledW - bottomRadius) }}
          >
            <LiquidWave
              width={Math.max(40, scaledW - bottomRadius)}
              active={waveActive}
              accentHex={accentHex}
              compact={!expanded}
            />
          </div>
        )}
      </div>
    </div>
  );
}
