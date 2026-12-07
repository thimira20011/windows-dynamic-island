import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ClipboardTab } from "./components/ClipboardTab";
import { CompactPill } from "./components/CompactPill";
import { HeaderNav } from "./components/HeaderNav";
import { HomeTab } from "./components/HomeTab";
import { LiquidWave } from "./components/LiquidWave";
import { SettingsTab } from "./components/SettingsTab";
import { TextToolsTab } from "./components/TextToolsTab";
import { UpcomingTab } from "./components/UpcomingTab";
import {
  clearUnpinnedClipboard,
  deleteClipboardItem,
  getBootstrapState,
  getSyncedLyrics,
  isTauriRuntime,
  launchPinnedApp,
  pasteClipboardItem,
  pickAndPinApp,
  quitApp,
  refreshAudio,
  removePinnedApp,
  sendMediaCommand,
  setAudioDevice,
  setAudioVolume,
  setHitRegion,
  setTypingFocus,
  stripClipboardPlainText,
  subscribeIslandEvents,
  toggleAudioMute,
  toggleClipboardPin,
  updateSettings,
} from "./lib/bridge";
import { buildTopNotchPath } from "./lib/notchGeometry";
import {
  DEFAULT_SETTINGS,
  type Activity,
  type AudioState,
  type ClipboardItem,
  type IslandSettings,
  type LyricLine,
  type MediaCommand,
  type MediaSnapshot,
  type MonitorDescriptor,
  type PinnedApp,
  type SystemTelemetry,
  type TabId,
} from "./types";

const CANVAS_WIDTH = 840;
const HOVER_LEAVE_GRACE_MS = 180;

const COMPACT_IDLE_W = 216;
const COMPACT_ACTIVE_W = 304;
const COMPACT_H = 38;
const STEALTH_W = 112;
const STEALTH_H = 6;
const EXPANDED_W = 684;
const EXPANDED_H = 352;

const PIXEL_SHIFT_ORBIT: ReadonlyArray<{ x: number; y: number }> = [
  { x: 0, y: 0 },
  { x: 2, y: 0 },
  { x: 2, y: 1 },
  { x: 0, y: 1 },
  { x: -2, y: 1 },
  { x: -2, y: 0 },
];

const EMPTY_MEDIA: MediaSnapshot = {
  title: "",
  artist: "",
  album: "",
  sourceApp: "",
  status: "none",
  canPlayPause: false,
  canNext: false,
  canPrevious: false,
  canSeek: false,
  positionSecs: 0,
  durationSecs: 0,
  sampledAtMs: 0,
  artworkDataUrl: null,
  accentHex: null,
};

const EMPTY_AUDIO: AudioState = {
  volumePercent: 50,
  muted: false,
  defaultDeviceId: null,
  defaultDeviceName: "Speakers",
  devices: [],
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

function findActiveLyric(lines: LyricLine[], posSecs: number): string | null {
  if (lines.length === 0) return null;
  let lo = 0;
  let hi = lines.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].timeSecs <= posSecs + 0.15) lo = mid + 1;
    else hi = mid;
  }
  return lo > 0 ? lines[lo - 1].text : null;
}

export function App() {
  const [settings, setSettings] = useState<IslandSettings>(DEFAULT_SETTINGS);
  const [media, setMedia] = useState<MediaSnapshot>(EMPTY_MEDIA);
  const [audio, setAudio] = useState<AudioState>(EMPTY_AUDIO);
  const [activity, setActivity] = useState<Activity>({ kind: "idle" });
  const [telemetry, setTelemetry] = useState<SystemTelemetry>(EMPTY_TELEMETRY);
  const [clipboard, setClipboard] = useState<ClipboardItem[]>([]);
  const [pinnedApps, setPinnedApps] = useState<PinnedApp[]>([]);
  const [monitors, setMonitors] = useState<MonitorDescriptor[]>([]);
  const [lyrics, setLyrics] = useState<LyricLine[]>([]);
  const [livePosSecs, setLivePosSecs] = useState(0);

  const [hovered, setHovered] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [activeTab, setActiveTab] = useState<TabId>("home");
  const [notice, setNotice] = useState<string | null>(null);
  const [isOledIdle, setIsOledIdle] = useState(false);
  const [shiftStep, setShiftStep] = useState(0);

  const leaveTimerRef = useRef<number | null>(null);
  const noticeTimerRef = useRef<number | null>(null);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => setNotice(null), 2200);
  }, []);

  const accentHex = useMemo(() => {
    if (media.accentHex && media.status === "playing") {
      return media.accentHex;
    }
    return settings.surface === "frostedLight" ? "#d94660" : "#e85d75";
  }, [media.accentHex, media.status, settings.surface]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
    document.documentElement.setAttribute("data-surface", settings.surface);
    document.documentElement.style.setProperty("--island-accent-dynamic", accentHex);
  }, [settings.theme, settings.surface, accentHex]);

  // Bootstrap initial state & subscribe to Rust push events.
  useEffect(() => {
    let active = true;
    void getBootstrapState().then((data) => {
      if (!active) return;
      setSettings(data.settings);
      setMedia(data.media);
      setAudio(data.audio);
      setActivity(data.activity);
      setTelemetry(data.telemetry);
      setClipboard(data.clipboard);
      setPinnedApps(data.pinnedApps);
      setMonitors(data.monitors);
      setLivePosSecs(data.media.positionSecs);
    });

    let cleanup: (() => void) | null = null;
    void subscribeIslandEvents({
      onHoverChange: (isOver) => setHovered(isOver),
      onMediaUpdate: (nextMedia) => {
        setMedia(nextMedia);
        setLivePosSecs(nextMedia.positionSecs);
      },
      onAudioUpdate: (nextAudio) => setAudio(nextAudio),
      onActivityUpdate: (nextActivity) => setActivity(nextActivity),
      onTelemetryUpdate: (nextTelemetry) => setTelemetry(nextTelemetry),
      onClipboardUpdate: (item) => {
        setClipboard((prev) => {
          const without = prev.filter((p) => p.id !== item.id);
          const next = [item, ...without];
          next.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.createdAt - a.createdAt);
          return next.slice(0, 80);
        });
      },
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
      if (active) cleanup = unlisten;
      else unlisten();
    });

    return () => {
      active = false;
      cleanup?.();
    };
  }, []);

  // Fetch synced lyrics only when track identity changes (backed by local SQLite cache).
  useEffect(() => {
    if (!settings.syncedLyricsEnabled || !media.title || media.status === "none") {
      setLyrics([]);
      return;
    }
    let active = true;
    void getSyncedLyrics(
      media.title,
      media.artist,
      media.album,
      media.durationSecs > 0 ? media.durationSecs : null
    ).then((lines) => {
      if (active) setLyrics(lines);
    });
    return () => {
      active = false;
    };
  }, [media.title, media.artist, media.album, media.durationSecs, media.status, settings.syncedLyricsEnabled]);

  // Lightweight 1 Hz playback position interpolation ONLY while playing & visible.
  useEffect(() => {
    if (media.status !== "playing" || media.durationSecs <= 0) return;
    const tick = () => {
      const elapsed = media.sampledAtMs > 0 ? (Date.now() - media.sampledAtMs) / 1000 : 0;
      setLivePosSecs(Math.min(media.durationSecs, Math.max(0, media.positionSecs + elapsed)));
    };
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [media.status, media.positionSecs, media.durationSecs, media.sampledAtMs]);

  // Refresh WASAPI audio state immediately whenever expanded.
  useEffect(() => {
    if (expanded) refreshAudio();
  }, [expanded]);

  // Hover-to-expand with short leave grace period.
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
      if (leaveTimerRef.current !== null) window.clearTimeout(leaveTimerRef.current);
    };
  }, [hovered, pinned]);

  // OLED Care idle timer: triggers Dim or Stealth Whisper collapse after idleTimeoutSecs.
  const hasHighPriorityActivity =
    activity.kind === "download" ||
    activity.kind === "agentAttention" ||
    activity.kind === "privacy" ||
    activity.kind === "screenRecording" ||
    media.status === "playing";

  useEffect(() => {
    if (
      !settings.oledCare.enabled ||
      settings.oledCare.idleBehavior === "off" ||
      expanded ||
      hovered ||
      pinned ||
      hasHighPriorityActivity
    ) {
      setIsOledIdle(false);
      return;
    }
    const ms = Math.max(10, settings.oledCare.idleTimeoutSecs) * 1000;
    const id = window.setTimeout(() => setIsOledIdle(true), ms);
    return () => window.clearTimeout(id);
  }, [
    settings.oledCare.enabled,
    settings.oledCare.idleBehavior,
    settings.oledCare.idleTimeoutSecs,
    expanded,
    hovered,
    pinned,
    hasHighPriorityActivity,
  ]);

  // OLED Care 60-second Micro Pixel Shift orbit (0% CPU overhead).
  useEffect(() => {
    if (!settings.oledCare.enabled || !settings.oledCare.pixelShift || expanded) {
      return;
    }
    const id = window.setInterval(() => {
      setShiftStep((prev) => (prev + 1) % PIXEL_SHIFT_ORBIT.length);
    }, 60_000);
    return () => window.clearInterval(id);
  }, [settings.oledCare.enabled, settings.oledCare.pixelShift, expanded]);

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

  const isStealthCollapsed =
    !expanded &&
    isOledIdle &&
    settings.oledCare.enabled &&
    settings.oledCare.idleBehavior === "stealthCollapse";
  const isOledDimmed =
    !expanded &&
    isOledIdle &&
    settings.oledCare.enabled &&
    settings.oledCare.idleBehavior === "dim";

  const activeLyric = useMemo(
    () => (settings.syncedLyricsEnabled ? findActiveLyric(lyrics, livePosSecs) : null),
    [lyrics, livePosSecs, settings.syncedLyricsEnabled]
  );

  const scale = settings.scale;
  const shoulderRadius = isStealthCollapsed ? 6 : expanded ? 18 : 13;
  const bottomRadius = isStealthCollapsed ? 4 : expanded ? 24 : 18;

  const baseBodyW = expanded
    ? EXPANDED_W
    : isStealthCollapsed
      ? STEALTH_W
      : hasHighPriorityActivity
        ? COMPACT_ACTIVE_W
        : COMPACT_IDLE_W;
  const baseBodyH = expanded ? EXPANDED_H : isStealthCollapsed ? STEALTH_H : COMPACT_H;

  const scaledW = Math.round(baseBodyW * scale);
  const scaledH = Math.round(baseBodyH * scale);
  const totalSvgW = scaledW + shoulderRadius * 2;
  const waveActive =
    settings.liquidWaveEnabled && media.status === "playing" && !isStealthCollapsed;
  const waveH = waveActive ? (expanded ? 14 : 10) : 0;

  // Report generous hit target in stealth mode (22px tall) so hovering top-center wakes it effortlessly.
  useEffect(() => {
    const x = (CANVAS_WIDTH - totalSvgW) * 0.5;
    setHitRegion({
      x,
      y: 0,
      width: totalSvgW,
      height: Math.max(isStealthCollapsed ? 22 : scaledH, scaledH + waveH),
    });
  }, [totalSvgW, scaledH, waveH, isStealthCollapsed]);

  const notchPath = useMemo(
    () => buildTopNotchPath(scaledW, scaledH, shoulderRadius, bottomRadius),
    [scaledW, scaledH, shoulderRadius, bottomRadius]
  );

  const isGlassSurface = settings.surface !== "oledBlack";
  const showCollapsedRim = !settings.oledCare.enabled || expanded || isGlassSurface;

  const handleSettingsChange = useCallback((next: IslandSettings) => {
    setSettings(next);
    void updateSettings(next);
  }, []);

  const handleMediaCommand = useCallback((cmd: MediaCommand) => {
    sendMediaCommand(cmd);
  }, []);

  const handlePasteText = useCallback(
    (text: string) => {
      setPinned(false);
      setHovered(false);
      void pasteClipboardItem(text).catch((err) => showNotice(String(err)));
    },
    [showNotice]
  );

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
          filter: isStealthCollapsed
            ? "none"
            : "drop-shadow(0 12px 24px rgba(0, 0, 0, 0.36))",
        }}
      >
        {/* Flush y=0 Concave Shoulder Fillet Notch Silhouette + Liquid Glass Specular Rim */}
        <svg
          width={totalSvgW}
          height={scaledH}
          viewBox={`0 0 ${totalSvgW} ${scaledH}`}
          className="pointer-events-none absolute top-0 left-0 block"
          aria-hidden="true"
        >
          <defs>
            <linearGradient id="glassSpecular" x1="0%" y1="0%" x2="0%" y2="100%">
              <stop offset="0%" stopColor="var(--island-shell-specular)" />
              <stop offset="45%" stopColor="transparent" />
              <stop offset="100%" stopColor="var(--island-shell-rim)" />
            </linearGradient>
          </defs>
          <path d={notchPath} fill="var(--island-shell)" />
          {isGlassSurface && !isStealthCollapsed && (
            <path d={notchPath} fill="url(#glassSpecular)" opacity="0.42" />
          )}
          {showCollapsedRim && !isStealthCollapsed && (
            <path
              d={notchPath}
              fill="none"
              stroke="var(--island-shell-rim)"
              strokeWidth="1"
            />
          )}
        </svg>

        {/* Scaled Inner Content Layer */}
        <div
          className="relative z-10 overflow-hidden"
          style={{
            width: scaledW,
            height: scaledH,
          }}
        >
          {isStealthCollapsed ? (
            <div className="flex h-full w-full items-center justify-center">
              <span
                className="h-[2px] w-12 rounded-full opacity-25"
                style={{ backgroundColor: "var(--island-text-secondary)" }}
              />
            </div>
          ) : (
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
                        audio={audio}
                        telemetry={telemetry}
                        pinnedApps={pinnedApps}
                        accentHex={accentHex}
                        livePositionSecs={livePosSecs}
                        activeLyric={activeLyric}
                        onMediaCommand={handleMediaCommand}
                        onSetVolume={(pct) => {
                          setAudio((prev) => ({
                            ...prev,
                            volumePercent: pct,
                            muted: pct === 0 ? prev.muted : false,
                          }));
                          setAudioVolume(pct);
                        }}
                        onToggleMute={() => {
                          setAudio((prev) => ({ ...prev, muted: !prev.muted }));
                          toggleAudioMute();
                        }}
                        onSelectAudioDevice={(id) => setAudioDevice(id)}
                        onStripPlainText={() => {
                          void stripClipboardPlainText().then((ok) =>
                            showNotice(
                              ok ? "Clipboard stripped to plain text" : "No text on clipboard"
                            )
                          );
                        }}
                        onPinApp={() => {
                          void pickAndPinApp().then((apps) => setPinnedApps(apps));
                        }}
                        onLaunchApp={(path) => {
                          void launchPinnedApp(path).catch((e) => showNotice(String(e)));
                        }}
                        onRemoveApp={(id) => {
                          void removePinnedApp(id).then((apps) => {
                            setPinnedApps(apps);
                            showNotice("App unpinned");
                          });
                        }}
                        onNotice={showNotice}
                      />
                    )}
                    {activeTab === "clipboard" && (
                      <ClipboardTab
                        items={clipboard}
                        onPaste={handlePasteText}
                        onTogglePin={(id) => {
                          void toggleClipboardPin(id).then(setClipboard);
                        }}
                        onDelete={(id) => {
                          void deleteClipboardItem(id).then(setClipboard);
                        }}
                        onClearUnpinned={() => {
                          void clearUnpinnedClipboard().then((next) => {
                            setClipboard(next);
                            showNotice("Cleared unpinned history");
                          });
                        }}
                      />
                    )}
                    {activeTab === "textTools" && (
                      <TextToolsTab
                        latestClipText={clipboard[0]?.contentText ?? null}
                        onPasteIntoActive={handlePasteText}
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
                    {activeTab !== "home" &&
                      activeTab !== "clipboard" &&
                      activeTab !== "textTools" &&
                      activeTab !== "settings" && <UpcomingTab tab={activeTab} />}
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
                    activity={activity}
                    media={media}
                    telemetry={telemetry}
                    character={settings.character}
                    accentHex={accentHex}
                    hovered={hovered}
                    activeLyric={activeLyric}
                    oledDimmed={isOledDimmed}
                    pixelShift={
                      settings.oledCare.enabled && settings.oledCare.pixelShift
                        ? PIXEL_SHIFT_ORBIT[shiftStep]
                        : PIXEL_SHIFT_ORBIT[0]
                    }
                  />
                </div>
              )}
            </div>
          )}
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
