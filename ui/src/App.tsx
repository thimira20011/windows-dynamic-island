import { Coffee, Headphones, Mic, MicOff, Pin, Settings } from "lucide-react";
import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CompactPill } from "./components/CompactPill";
import { HeaderNav } from "./components/HeaderNav";
import type { QuickActionId } from "./components/HomeTab";
import { LiquidWave } from "./components/LiquidWave";
import { useNotchSpring } from "./hooks/useNotchSpring";
import { useOledCare } from "./hooks/useOledCare";
import { shapeUsesShoulders } from "./lib/notchGeometry";
import {
  adjustAudioVolume,
  checkForUpdates,
  clearShelfItems,
  clearUnpinnedClipboard,
  copyPlainText,
  createNaturalReminder,
  createNoteFolder,
  cycleAudioOutput,
  deleteClipboardItem,
  deleteNoteFolder,
  deleteReminder,
  dismissTimerAlert,
  exportProfileBackup,
  getBootstrapState,
  getCachedWeather,
  getSyncedLyrics,
  importProfileBackup,
  installAppUpdate,
  isTauriRuntime,
  launchPinnedApp,
  listClipboard,
  loadFolderNote,
  lockWorkstation,
  openExternalUrl,
  pasteClipboardImage,
  pasteClipboardItem,
  pickAndAddShelfFiles,
  pickAndPinApp,
  quitApp,
  refreshAudio,
  removePinnedApp,
  removeShelfItem,
  reorderPinnedApps,
  revealShelfItem,
  saveClipboardImageFile,
  saveNote,
  sendClipboardImageToShelf,
  sendMediaCommand,
  setAudioDevice,
  setAudioVolume,
  setHitRegion,
  setIslandVisibility,
  setKeepAwake,
  setTypingFocus,
  setWindowsDarkMode,
  sleepWorkstation,
  snoozeReminder,
  startCaptureTool,
  startShelfDrag,
  stopScreenRecording,
  stripClipboardPlainText,
  subscribeIslandEvents,
  timerAddMinute,
  timerPause,
  timerReset,
  timerSetPreset,
  timerStart,
  toggleAudioMute,
  toggleClipboardPin,
  toggleKeepAwake,
  toggleMicMute,
  toggleReminderDone,
  updateSettings,
} from "./lib/bridge";
import {
  DEFAULT_SETTINGS,
  type Activity,
  type AudioState,
  type ClipboardItem,
  type HomeTileId,
  type IslandSettings,
  type KeepAwakeSnapshot,
  type LyricLine,
  type MediaCommand,
  type MediaSnapshot,
  type MonitorDescriptor,
  type NoteFolder,
  type NoteItem,
  type PinnedApp,
  type QrScanResult,
  type RecordingStatus,
  type ReminderItem,
  type ShelfItem,
  type StatusHudEvent,
  type StopwatchState,
  type SurfaceMaterial,
  type SystemTelemetry,
  type TabId,
  type TimerSnapshot,
  type UpdateInfo,
  type VolumeHudEvent,
  type WeatherSnapshot,
} from "./types";

const HomeTab = lazy(() => import("./components/HomeTab").then((m) => ({ default: m.HomeTab })));
const ClipboardTab = lazy(() =>
  import("./components/ClipboardTab").then((m) => ({ default: m.ClipboardTab }))
);
const ShelfTab = lazy(() =>
  import("./components/ShelfTab").then((m) => ({ default: m.ShelfTab }))
);
const NoteTab = lazy(() => import("./components/NoteTab").then((m) => ({ default: m.NoteTab })));
const TextToolsTab = lazy(() =>
  import("./components/TextToolsTab").then((m) => ({ default: m.TextToolsTab }))
);
const AiChatTab = lazy(() =>
  import("./components/AiChatTab").then((m) => ({ default: m.AiChatTab }))
);
const WeatherTab = lazy(() =>
  import("./components/WeatherTab").then((m) => ({ default: m.WeatherTab }))
);
const TogglesTab = lazy(() =>
  import("./components/TogglesTab").then((m) => ({ default: m.TogglesTab }))
);
const SettingsTab = lazy(() =>
  import("./components/SettingsTab").then((m) => ({ default: m.SettingsTab }))
);
const CommandBarModal = lazy(() =>
  import("./components/CommandBarModal").then((m) => ({ default: m.CommandBarModal }))
);

const CANVAS_WIDTH = 840;
const ANCHOR_EDGE_INSET = 16;
const HOVER_LEAVE_GRACE_MS = 180;

const COMPACT_IDLE_W = 216;
const COMPACT_IDLE_NET_W = 296;
const COMPACT_IDLE_NET_SHELF_W = 324;
const COMPACT_ACTIVE_W = 304;
const COMPACT_H = 38;
const STEALTH_W = 112;
const STEALTH_H = 6;
const DODGE_W = 92;
const DODGE_H = 4;
const EXPANDED_W = 688;
const EXPANDED_H = 358;

const TEXT_INPUT_TYPES = new Set([
  "text",
  "search",
  "url",
  "email",
  "password",
  "number",
  "tel",
]);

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
  micMuted: false,
  hasMic: false,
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
  netDownBps: 0,
  netUpBps: 0,
  timeShort: "00:00",
  timeFull: "00:00:00",
  dateLabel: "",
};

const EMPTY_TIMER: TimerSnapshot = {
  running: false,
  remainingSecs: 25 * 60,
  totalSecs: 25 * 60,
  endsAtMs: null,
};

const EMPTY_KEEP_AWAKE: KeepAwakeSnapshot = {
  active: false,
  durationMins: null,
  endsAtMs: null,
  remainingSecs: null,
  autoApp: null,
};

/** Plays a soft two-tone Web Audio sine chime (zero audio asset files, zero idle overhead). */
function playGentleChime(): void {
  try {
    const AudioCtx = window.AudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const now = ctx.currentTime;
    const notes = [587.33, 880.0]; // D5 -> A5
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, now + idx * 0.14);
      gain.gain.setValueAtTime(0.001, now + idx * 0.14);
      gain.gain.exponentialRampToValueAtTime(0.12, now + idx * 0.14 + 0.03);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + idx * 0.14 + 0.5);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + idx * 0.14);
      osc.stop(now + idx * 0.14 + 0.55);
    });
    window.setTimeout(() => void ctx.close(), 900);
  } catch {
    // Audio playback may be restricted by OS policy; visual alert still appears.
  }
}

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

function isKeyboardTextElement(target: EventTarget | null): boolean {
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) {
    return true;
  }
  if (target instanceof HTMLInputElement) {
    return TEXT_INPUT_TYPES.has(target.type);
  }
  return false;
}

function TabLoadingFallback() {
  return (
    <div className="flex h-full w-full items-center justify-center">
      <span
        className="h-5 w-5 animate-spin rounded-full border-2 border-t-transparent"
        style={{ borderColor: "var(--island-hairline)", borderTopColor: "transparent" }}
      />
    </div>
  );
}

export function App() {
  const [settings, setSettings] = useState<IslandSettings>(DEFAULT_SETTINGS);
  const [isWindowsDark, setIsWindowsDark] = useState(true);
  const [media, setMedia] = useState<MediaSnapshot>(EMPTY_MEDIA);
  const [audio, setAudio] = useState<AudioState>(EMPTY_AUDIO);
  const [activity, setActivity] = useState<Activity>({ kind: "idle" });
  const [telemetry, setTelemetry] = useState<SystemTelemetry>(EMPTY_TELEMETRY);
  const [clipboard, setClipboard] = useState<ClipboardItem[]>([]);
  const [clipboardCount, setClipboardCount] = useState<number>(0);
  const [pinnedApps, setPinnedApps] = useState<PinnedApp[]>([]);
  const [shelfItems, setShelfItems] = useState<ShelfItem[]>([]);
  const [shelfDragHover, setShelfDragHover] = useState(false);
  const [noteFolders, setNoteFolders] = useState<NoteFolder[]>([]);
  const [activeNote, setActiveNote] = useState<NoteItem | null>(null);
  const [reminders, setReminders] = useState<ReminderItem[]>([]);
  const [timer, setTimer] = useState<TimerSnapshot>(EMPTY_TIMER);
  const [keepAwake, setKeepAwakeState] = useState<KeepAwakeSnapshot>(EMPTY_KEEP_AWAKE);
  const [noteClockMode, setNoteClockMode] = useState<"timer" | "stopwatch">("timer");
  const [stopwatch, setStopwatch] = useState<StopwatchState>({
    running: false,
    startedAtMs: null,
    accumulatedMs: 0,
    laps: [],
  });
  const [recording, setRecording] = useState<RecordingStatus>({
    active: false,
    elapsedSecs: 0,
    format: "MP4",
    outputPath: null,
  });
  const [alertBanner, setAlertBanner] = useState<string | null>(null);
  const [qrBanner, setQrBanner] = useState<QrScanResult | null>(null);
  const [weather, setWeather] = useState<WeatherSnapshot | null>(null);
  const [commandOpen, setCommandOpen] = useState(false);
  const [streamingThreadId, setStreamingThreadId] = useState<number | null>(null);
  const [streamingText, setStreamingText] = useState("");
  const [netDownHistory, setNetDownHistory] = useState<number[]>(() => Array(24).fill(0));
  const [netUpHistory, setNetUpHistory] = useState<number[]>(() => Array(24).fill(0));
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<number | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [volumeHud, setVolumeHud] = useState<VolumeHudEvent | null>(null);
  const [statusHud, setStatusHud] = useState<StatusHudEvent | null>(null);
  const [collapsedIdleLowMem, setCollapsedIdleLowMem] = useState(false);
  const [monitors, setMonitors] = useState<MonitorDescriptor[]>([]);
  const [lyrics, setLyrics] = useState<LyricLine[]>([]);
  const [livePosSecs, setLivePosSecs] = useState(0);

  const audioPeakRef = useRef<number>(0);
  const netDownRef = useRef<number[]>(Array(24).fill(0));
  const netUpRef = useRef<number[]>(Array(24).fill(0));
  const preferredDarkSurfaceRef = useRef<Exclude<SurfaceMaterial, "frostedLight">>("oledBlack");

  const [hovered, setHovered] = useState(false);
  const [tabDodged, setTabDodged] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [renderExpandedLayer, setRenderExpandedLayer] = useState(false);
  const [fullscreenHidden, setFullscreenHidden] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [quickMenuOpen, setQuickMenuOpen] = useState(false);
  const [activeTab, setActiveTab] = useState<TabId>("home");
  const [notice, setNotice] = useState<string | null>(null);

  const expandedRef = useRef(false);
  const activeTabRef = useRef<TabId>("home");
  expandedRef.current = expanded;
  activeTabRef.current = activeTab;

  const leaveTimerRef = useRef<number | null>(null);
  const noticeTimerRef = useRef<number | null>(null);
  const volumeHudTimerRef = useRef<number | null>(null);
  const statusHudTimerRef = useRef<number | null>(null);
  const quickActionRef = useRef<(id: QuickActionId) => void>(() => {});
  const compactWheelRef = useRef<HTMLDivElement | null>(null);
  const audioRef = useRef<AudioState>(audio);
  audioRef.current = audio;

  const showVolumeHud = useCallback((hud: VolumeHudEvent) => {
    setVolumeHud(hud);
    if (volumeHudTimerRef.current !== null) {
      window.clearTimeout(volumeHudTimerRef.current);
    }
    volumeHudTimerRef.current = window.setTimeout(() => {
      volumeHudTimerRef.current = null;
      setVolumeHud(null);
    }, 1400);
  }, []);

  const showStatusHud = useCallback((hud: StatusHudEvent) => {
    setStatusHud(hud);
    if (statusHudTimerRef.current !== null) {
      window.clearTimeout(statusHudTimerRef.current);
    }
    statusHudTimerRef.current = window.setTimeout(() => {
      statusHudTimerRef.current = null;
      setStatusHud(null);
    }, 1800);
  }, []);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => setNotice(null), 2400);
  }, []);

  // Remember the user's chosen dark material so Follow Windows Theme returns to it cleanly.
  useEffect(() => {
    if (settings.surface !== "frostedLight") {
      preferredDarkSurfaceRef.current = settings.surface;
    }
  }, [settings.surface]);

  const effectiveSurface: SurfaceMaterial = settings.followSystemTheme
    ? isWindowsDark
      ? preferredDarkSurfaceRef.current
      : "frostedLight"
    : settings.surface;
  const effectiveTheme = effectiveSurface === "frostedLight" ? "light" : "dark";

  const hasMediaSession =
    (media.status === "playing" || media.status === "paused") &&
    (media.title.length > 0 || media.artist.length > 0);

  // Custom accent override takes priority; otherwise keep live cover-art accent across Playing & Paused.
  const accentHex = useMemo(() => {
    if (settings.accentColor) {
      return settings.accentColor;
    }
    if (media.accentHex && hasMediaSession) {
      return media.accentHex;
    }
    return effectiveSurface === "frostedLight" ? "#be123c" : "#e85d75";
  }, [settings.accentColor, media.accentHex, hasMediaSession, effectiveSurface]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", effectiveTheme);
    document.documentElement.setAttribute("data-surface", effectiveSurface);
    document.documentElement.style.setProperty("--island-accent-dynamic", accentHex);
    document.documentElement.style.setProperty(
      "--island-glass-opacity",
      String(Math.max(0.25, Math.min(0.96, settings.glassOpacity ?? 0.74)))
    );
  }, [effectiveTheme, effectiveSurface, settings.glassOpacity, accentHex]);

  // Bootstrap initial state & subscribe to Rust push events (zero unprompted startup network calls).
  useEffect(() => {
    let active = true;
    let updateTimer: number | null = null;

    void getBootstrapState().then((data) => {
      if (!active) return;
      setSettings(data.settings);
      setIsWindowsDark(data.windowsDarkMode);
      setMedia(data.media);
      setAudio(data.audio);
      setActivity(data.activity);
      setTelemetry(data.telemetry);
      setClipboard(data.clipboard);
      setClipboardCount(data.clipboardCount ?? data.clipboard.length);
      setPinnedApps(data.pinnedApps);
      setShelfItems(data.shelfItems);
      setNoteFolders(data.noteFolders);
      setActiveNote(data.activeNote);
      setReminders(data.reminders);
      setTimer(data.timer);
      setKeepAwakeState(data.keepAwake ?? EMPTY_KEEP_AWAKE);
      setRecording(data.recording);
      setMonitors(data.monitors);
      setLivePosSecs(data.media.positionSecs);

      // Only check GitHub Releases automatically when opted in (default: true).
      if (data.settings.autoCheckUpdates) {
        updateTimer = window.setTimeout(() => {
          void checkForUpdates()
            .then((info) => {
              if (active) setUpdateInfo(info);
            })
            .catch(() => {});
        }, 5000);
      }
    });

    // Warm locally cached weather from SQLite ONLY — zero outbound network/IP geolocation on boot.
    void getCachedWeather()
      .then((snap) => {
        if (active && snap) setWeather(snap);
      })
      .catch(() => {});

    let cleanup: (() => void) | null = null;
    void subscribeIslandEvents({
      onHoverChange: (isOver) => setHovered(isOver),
      onTabDodgeChange: (dodged) => setTabDodged(dodged),
      onVolumeHud: (hud) => showVolumeHud(hud),
      onStatusHud: (hud) => showStatusHud(hud),
      onQuickHotkey: (action) => {
        if (action === "clipboard") {
          setActiveTab("clipboard");
          setPinned(true);
          setExpanded(true);
          setRenderExpandedLayer(true);
        } else {
          quickActionRef.current(action);
        }
      },
      onMediaUpdate: (nextMedia) => {
        setMedia(nextMedia);
        setLivePosSecs(nextMedia.positionSecs);
      },
      onAudioUpdate: (nextAudio) => setAudio(nextAudio),
      onActivityUpdate: (nextActivity) => setActivity(nextActivity),
      onTelemetryUpdate: (nextTelemetry) => {
        setTelemetry(nextTelemetry);
        // Mutate fixed 24-slot buffers in place (0 GC allocations while collapsed) and only
        // snapshot to React state when the Home oscilloscope is actually visible.
        const downBuf = netDownRef.current;
        const upBuf = netUpRef.current;
        for (let i = 0; i < 23; i++) {
          downBuf[i] = downBuf[i + 1];
          upBuf[i] = upBuf[i + 1];
        }
        downBuf[23] = nextTelemetry.netDownBps;
        upBuf[23] = nextTelemetry.netUpBps;
        if (expandedRef.current && activeTabRef.current === "home") {
          setNetDownHistory([...downBuf]);
          setNetUpHistory([...upBuf]);
        }
      },
      onClipboardUpdate: (item) => {
        setClipboardCount((prev) => Math.max(prev + 1, 1));
        if (expandedRef.current && activeTabRef.current === "clipboard") {
          setClipboard((prev) => {
            const without = prev.filter((p) => p.id !== item.id);
            const next = [item, ...without];
            next.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.createdAt - a.createdAt);
            return next.slice(0, 80);
          });
        }
      },
      onSettingsUpdate: (nextSettings) => setSettings(nextSettings),
      onTrayAction: (action) => {
        if (action === "togglePin") {
          setPinned((prev) => !prev);
        } else if (action === "openSettings") {
          setPinned(true);
          setActiveTab("settings");
        } else if (action === "checkUpdates") {
          setPinned(true);
          setActiveTab("settings");
          setCheckingUpdate(true);
          setUpdateError(null);
          void checkForUpdates()
            .then((info) => {
              setUpdateInfo(info);
              showNotice(
                info.updateAvailable
                  ? `Update v${info.latestVersion} available!`
                  : `Up to date (v${info.currentVersion})`
              );
            })
            .catch((err) => {
              const msg = err instanceof Error ? err.message : String(err);
              setUpdateError(msg);
              showNotice(msg);
            })
            .finally(() => setCheckingUpdate(false));
        }
      },
      onMediaNotice: (msg) => showNotice(msg),
      onShelfUpdate: (items) => setShelfItems(items),
      onShelfDragHover: (activeDrag) => {
        setShelfDragHover(activeDrag);
        if (activeDrag) {
          setActiveTab("shelf");
          setHovered(true);
        }
      },
      onTimerUpdate: (nextTimer) => setTimer(nextTimer),
      onKeepAwakeUpdate: (nextAwake) => setKeepAwakeState(nextAwake),
      onTimerAlert: (label) => {
        playGentleChime();
        setAlertBanner(label);
        setActiveTab("note");
        setPinned(true);
      },
      onReminderDue: (rem) => {
        playGentleChime();
        setAlertBanner(`Reminder: ${rem.title}`);
        setActiveTab("note");
        setPinned(true);
      },
      onCaptureNotice: (msg) => showNotice(msg),
      onQrResult: (res) => {
        setQrBanner(res);
        setPinned(true);
        showNotice("QR code copied to clipboard");
      },
      onRecordingUpdate: (status) => setRecording(status),
      onOpenCommandBar: () => {
        setPinned(true);
        setExpanded(true);
        setRenderExpandedLayer(true);
        setCommandOpen(true);
        setTypingFocus(true);
      },
      onAiStream: (ev) => {
        if (ev.done) {
          setStreamingThreadId(null);
          setStreamingText("");
          if (ev.error && activeTabRef.current !== "aiChat") {
            showNotice(`AI: ${ev.error}`);
          }
        } else {
          setStreamingThreadId(ev.threadId);
          setStreamingText((prev) => prev + ev.delta);
        }
      },
      onAudioPeak: (peak) => {
        audioPeakRef.current = peak;
      },
      onUpdateProgress: (pct) => {
        setUpdateProgress(pct);
      },
      onFullscreenHidden: (hidden) => {
        setFullscreenHidden(hidden);
        if (hidden) {
          setHovered(false);
          setTabDodged(false);
          setPinned(false);
        }
      },
      onSystemTheme: (dark) => {
        setIsWindowsDark(dark);
      },
    }).then((unlisten) => {
      if (active) cleanup = unlisten;
      else unlisten();
    });

    return () => {
      active = false;
      if (updateTimer !== null) window.clearTimeout(updateTimer);
      if (volumeHudTimerRef.current !== null) window.clearTimeout(volumeHudTimerRef.current);
      if (statusHudTimerRef.current !== null) window.clearTimeout(statusHudTimerRef.current);
      cleanup?.();
    };
  }, [showNotice, showVolumeHud, showStatusHud]);

  // Lazy-load clipboard history (including base64 image thumbnails) ONLY while Clipboard tab is
  // open, and drop the heavy JS array once collapsed so V8 can reclaim heap immediately.
  useEffect(() => {
    if (!expanded) {
      setClipboard((prev) => (prev.length > 0 ? [] : prev));
      return;
    }
    if (activeTab !== "clipboard") return;
    let active = true;
    void listClipboard()
      .then((items) => {
        if (!active) return;
        setClipboard(items);
        setClipboardCount(items.length);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [expanded, activeTab]);

  // Engage WebView2 LOW memory target + working-set trim 6s after collapsing.
  useEffect(() => {
    if (expanded || fullscreenHidden) {
      setCollapsedIdleLowMem(false);
      return;
    }
    const id = window.setTimeout(() => setCollapsedIdleLowMem(true), 6_000);
    return () => window.clearTimeout(id);
  }, [expanded, fullscreenHidden]);

  // Flush buffered network sparkline history immediately whenever Home tab becomes visible.
  useEffect(() => {
    if (expanded && activeTab === "home") {
      setNetDownHistory([...netDownRef.current]);
      setNetUpHistory([...netUpRef.current]);
    }
  }, [expanded, activeTab]);

  // Fetch synced lyrics once per track identity (cached permanently in SQLite).
  useEffect(() => {
    if (
      !settings.syncedLyricsEnabled ||
      !media.title ||
      media.status === "none" ||
      media.status === "stopped"
    ) {
      setLyrics((prev) => (prev.length > 0 ? [] : prev));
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
  }, [
    media.title,
    media.artist,
    media.album,
    media.durationSecs,
    media.status,
    settings.syncedLyricsEnabled,
  ]);

  // Run 1 Hz playback position interpolation ONLY when actually visible (Home scrubber or active lyrics).
  const needsLivePlaybackClock =
    !fullscreenHidden &&
    media.status === "playing" &&
    media.durationSecs > 0 &&
    ((expanded && activeTab === "home") || (settings.syncedLyricsEnabled && lyrics.length > 0));

  useEffect(() => {
    if (!needsLivePlaybackClock) return;
    const tick = () => {
      const elapsed = media.sampledAtMs > 0 ? (Date.now() - media.sampledAtMs) / 1000 : 0;
      setLivePosSecs(Math.min(media.durationSecs, Math.max(0, media.positionSecs + elapsed)));
    };
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [
    needsLivePlaybackClock,
    media.positionSecs,
    media.durationSecs,
    media.sampledAtMs,
  ]);

  useEffect(() => {
    if (expanded) refreshAudio();
  }, [expanded]);

  useEffect(() => {
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
    if (pinned || shelfDragHover) {
      setExpanded(true);
      setRenderExpandedLayer(true);
      setQuickMenuOpen(false);
    } else if (quickMenuOpen) {
      if (!hovered) {
        leaveTimerRef.current = window.setTimeout(() => {
          setQuickMenuOpen(false);
          setExpanded(false);
          setTypingFocus(false);
        }, HOVER_LEAVE_GRACE_MS);
      }
    } else if (hovered) {
      setExpanded(true);
      setRenderExpandedLayer(true);
    } else {
      leaveTimerRef.current = window.setTimeout(() => {
        setExpanded(false);
        setTypingFocus(false);
      }, HOVER_LEAVE_GRACE_MS);
    }
    return () => {
      if (leaveTimerRef.current !== null) window.clearTimeout(leaveTimerRef.current);
    };
  }, [hovered, pinned, shelfDragHover, quickMenuOpen]);

  const hasHighPriorityActivity =
    volumeHud !== null ||
    statusHud !== null ||
    activity.kind === "download" ||
    activity.kind === "agentAttention" ||
    activity.kind === "privacy" ||
    activity.kind === "screenRecording" ||
    activity.kind === "timerRunning" ||
    activity.kind === "timerAlert" ||
    (activity.kind === "meeting" && (activity.inProgress || activity.startsInMins <= 5)) ||
    media.status === "playing";

  const { isStealthCollapsed, isOledDimmed, pixelShift } = useOledCare(
    settings.oledCare,
    expanded,
    hovered,
    pinned,
    hasHighPriorityActivity,
    fullscreenHidden
  );

  const isTabDodged = !expanded && tabDodged;
  const isTucked = isStealthCollapsed || isTabDodged;

  // Sync live visibility mode to Rust backend so telemetry/WASAPI/WebView2 trim cleanly while collapsed/idle.
  useEffect(() => {
    setIslandVisibility(expanded, isTucked, collapsedIdleLowMem);
  }, [expanded, isTucked, collapsedIdleLowMem]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setPinned(false);
        setHovered(false);
        setQuickMenuOpen(false);
        setTypingFocus(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const activeLyric = useMemo(
    () => (settings.syncedLyricsEnabled ? findActiveLyric(lyrics, livePosSecs) : null),
    [lyrics, livePosSecs, settings.syncedLyricsEnabled]
  );

  const scale = settings.scale;
  const isFloatingPill = settings.shape === "floatingPill";
  const topOffset = isFloatingPill ? (isTucked ? 3 : 8) : 0;
  const targetShoulder = shapeUsesShoulders(settings.shape)
    ? isTabDodged
      ? 5
      : isStealthCollapsed
        ? 6
        : expanded
          ? 18
          : 13
    : 0;
  const targetBottom = isTabDodged ? 3 : isStealthCollapsed ? 4 : expanded ? 24 : 18;
  const compactBaseW =
    (hasHighPriorityActivity
      ? COMPACT_ACTIVE_W
      : settings.showNetworkSpeed
        ? shelfItems.length > 0
          ? COMPACT_IDLE_NET_SHELF_W
          : COMPACT_IDLE_NET_W
        : COMPACT_IDLE_W) + (!hasHighPriorityActivity && keepAwake.active ? 24 : 0);
  const targetBodyW =
    (expanded ? EXPANDED_W : isTabDodged ? DODGE_W : isStealthCollapsed ? STEALTH_W : compactBaseW) *
    scale;
  const targetBodyH = expanded
    ? EXPANDED_H * scale
    : isTabDodged
      ? DODGE_H
      : isStealthCollapsed
        ? STEALTH_H * scale
        : COMPACT_H * scale;

  const waveActive =
    !fullscreenHidden &&
    settings.liquidWaveEnabled &&
    media.status === "playing" &&
    !isTucked;
  const waveH = waveActive ? (expanded ? 14 : 10) : 0;

  // Report live target hit-test region to Win32 overlay worker (aligned with horizontal anchor
  // and keeping `y = 0` active above detached floating pills so top-edge wake has zero dead zone).
  useEffect(() => {
    const totalW = Math.round(targetBodyW + targetShoulder * 2);
    const showQuickMenu = !expanded && !isTucked && quickMenuOpen;
    const hitW = Math.max(totalW, showQuickMenu ? 304 : totalW);
    const x =
      settings.anchor === "left"
        ? ANCHOR_EDGE_INSET
        : settings.anchor === "right"
          ? Math.max(0, CANVAS_WIDTH - hitW - ANCHOR_EDGE_INSET)
          : (CANVAS_WIDTH - hitW) * 0.5;
    const bodyHitH = isTabDodged
      ? DODGE_H
      : Math.max(
          isStealthCollapsed ? 22 : Math.round(targetBodyH),
          Math.round(targetBodyH) + waveH
        );
    const quickMenuExtraH = showQuickMenu ? 48 : 0;
    setHitRegion({
      x,
      y: 0,
      width: hitW,
      height: bodyHitH + topOffset + quickMenuExtraH,
    });
  }, [
    targetBodyW,
    targetBodyH,
    targetShoulder,
    waveH,
    topOffset,
    settings.anchor,
    isStealthCollapsed,
    isTabDodged,
    expanded,
    isTucked,
    quickMenuOpen,
  ]);

  const handleCollapsedSettled = useCallback(() => {
    setRenderExpandedLayer(false);
  }, []);

  const isGlassSurface = effectiveSurface !== "oledBlack";

  const { refs, renderW, renderH, initialTotalW, initialPath } = useNotchSpring({
    shape: settings.shape,
    isGlassSurface,
    initialWidth: COMPACT_IDLE_W,
    initialHeight: COMPACT_H,
    targetBodyW,
    targetBodyH,
    targetShoulder,
    targetBottom,
    expanded,
    waveH,
    onCollapsedSettled: handleCollapsedSettled,
  });

  const showCollapsedRim = !settings.oledCare.enabled || expanded || isGlassSurface || isFloatingPill;
  const showShellShadow = !isTucked && !isOledDimmed && (expanded || isGlassSurface);

  const handleSettingsChange = useCallback((next: IslandSettings) => {
    setSettings(next);
    void updateSettings(next);
  }, []);

  const handleMediaCommand = useCallback((cmd: MediaCommand) => {
    sendMediaCommand(cmd);
  }, []);

  const handleTogglePlayPause = useCallback(() => {
    sendMediaCommand({ action: "togglePlayPause" });
  }, []);

  const handleStopRecording = useCallback(() => {
    void stopScreenRecording().then(setRecording);
  }, []);

  const handleToggleMicMute = useCallback(() => {
    setAudio((prev) => ({ ...prev, micMuted: !prev.micMuted }));
    toggleMicMute();
  }, []);

  const handleSetKeepAwake = useCallback((active: boolean, durationMins: number | null) => {
    void setKeepAwake(active, durationMins).then(setKeepAwakeState);
  }, []);

  const handleToggleKeepAwake = useCallback(() => {
    void toggleKeepAwake(null).then(setKeepAwakeState);
  }, []);

  const handleStopwatchToggle = useCallback(() => {
    const now = Date.now();
    setStopwatch((prev) => {
      if (prev.running && prev.startedAtMs !== null) {
        return {
          ...prev,
          running: false,
          startedAtMs: null,
          accumulatedMs: prev.accumulatedMs + Math.max(0, now - prev.startedAtMs),
        };
      }
      return {
        ...prev,
        running: true,
        startedAtMs: now,
      };
    });
  }, []);

  const handleStopwatchLap = useCallback(() => {
    const now = Date.now();
    setStopwatch((prev) => {
      const elapsed =
        prev.accumulatedMs +
        (prev.running && prev.startedAtMs !== null ? Math.max(0, now - prev.startedAtMs) : 0);
      if (elapsed <= 0) return prev;
      return {
        ...prev,
        laps: [...prev.laps.slice(-19), elapsed],
      };
    });
  }, []);

  const handleStopwatchReset = useCallback(() => {
    setStopwatch({ running: false, startedAtMs: null, accumulatedMs: 0, laps: [] });
  }, []);

  // Mouse-wheel volume control directly on the collapsed compact pill (no expansion needed).
  useEffect(() => {
    const el = compactWheelRef.current;
    if (!el) return;
    const handleWheel = (e: WheelEvent) => {
      if (expandedRef.current || e.deltaY === 0) return;
      e.preventDefault();
      e.stopPropagation();
      const delta = e.deltaY < 0 ? 4 : -4;
      const cur = audioRef.current.muted ? 0 : audioRef.current.volumePercent;
      const next = Math.max(0, Math.min(100, cur + delta));
      setAudio((prev) => ({
        ...prev,
        volumePercent: next,
        muted: next === 0,
      }));
      showVolumeHud({ volumePercent: next, muted: next === 0 });
      adjustAudioVolume(delta);
    };
    el.addEventListener("wheel", handleWheel, { passive: false });
    return () => el.removeEventListener("wheel", handleWheel);
  }, [showVolumeHud, isTucked]);

  const handleQuickAction = useCallback(
    (actionId: QuickActionId) => {
      if (actionId === "plain") {
        void stripClipboardPlainText().then((ok) =>
          showNotice(ok ? "Clipboard stripped to plain text" : "No text on clipboard")
        );
        return;
      }
      if (actionId === "command") {
        setPinned(true);
        setCommandOpen(true);
        setTypingFocus(true);
        return;
      }
      if (actionId === "micMute") {
        handleToggleMicMute();
        return;
      }
      if (actionId === "lockPc") {
        setPinned(false);
        setHovered(false);
        void lockWorkstation().catch((e) => showNotice(String(e)));
        return;
      }
      if (actionId === "sleepPc") {
        setPinned(false);
        setHovered(false);
        void sleepWorkstation().catch((e) => showNotice(String(e)));
        return;
      }
      if (actionId === "darkMode") {
        const nextDark = !isWindowsDark;
        void setWindowsDarkMode(nextDark)
          .then(() => showNotice(nextDark ? "Windows set to Dark Mode" : "Windows set to Light Mode"))
          .catch((e) => showNotice(String(e)));
        return;
      }
      if (actionId === "stopwatch") {
        setNoteClockMode("stopwatch");
        setActiveTab("note");
        return;
      }
      if (actionId === "keepAwake") {
        handleToggleKeepAwake();
        return;
      }
      if (actionId === "switchAudio") {
        cycleAudioOutput();
        return;
      }
      if (actionId === "settings") {
        setActiveTab("settings");
        return;
      }
      if (actionId === "record" && recording.active) {
        void stopScreenRecording().then((status) => setRecording(status));
        return;
      }
      const modeMap = {
        area: "area",
        fullscreen: "fullscreen",
        ocr: "ocr",
        qr: "qr",
        color: "color",
        record: "recordRegion",
      } as const;
      setPinned(false);
      setHovered(false);
      void startCaptureTool(modeMap[actionId]).catch((e) => showNotice(String(e)));
    },
    [recording.active, isWindowsDark, handleToggleMicMute, handleToggleKeepAwake, showNotice]
  );
  quickActionRef.current = handleQuickAction;

  const handleSlashCommand = useCallback(
    (cmd: string) => {
      switch (cmd) {
        case "/area":
          handleQuickAction("area");
          break;
        case "/fullscreen":
          handleQuickAction("fullscreen");
          break;
        case "/ocr":
          handleQuickAction("ocr");
          break;
        case "/qr":
          handleQuickAction("qr");
          break;
        case "/color":
          handleQuickAction("color");
          break;
        case "/record":
          handleQuickAction("record");
          break;
        case "/dark":
          void setWindowsDarkMode(true)
            .then(() => showNotice("Windows set to Dark Mode"))
            .catch((e) => showNotice(String(e)));
          break;
        case "/light":
          void setWindowsDarkMode(false)
            .then(() => showNotice("Windows set to Light Mode"))
            .catch((e) => showNotice(String(e)));
          break;
        case "/awake":
          handleToggleKeepAwake();
          break;
        case "/audio":
          cycleAudioOutput();
          break;
        case "/timer":
          setActiveTab("note");
          break;
        case "/clip":
          setActiveTab("clipboard");
          break;
        case "/weather":
          setActiveTab("weather");
          break;
        case "/ai":
          setActiveTab("aiChat");
          break;
        case "/toggles":
          setActiveTab("toggles");
          break;
        default:
          break;
      }
    },
    [handleQuickAction, handleToggleKeepAwake, showNotice]
  );

  const handlePasteText = useCallback(
    (text: string) => {
      setPinned(false);
      setHovered(false);
      void pasteClipboardItem(text).catch((err) => showNotice(String(err)));
    },
    [showNotice]
  );

  const handlePasteImage = useCallback(
    (id: number) => {
      setPinned(false);
      setHovered(false);
      void pasteClipboardImage(id).catch((err) => showNotice(String(err)));
    },
    [showNotice]
  );

  const handleCheckUpdate = useCallback(() => {
    setCheckingUpdate(true);
    setUpdateError(null);
    void checkForUpdates()
      .then((info) => {
        setUpdateInfo(info);
        showNotice(
          info.updateAvailable
            ? `Update v${info.latestVersion} available!`
            : `Up to date (v${info.currentVersion})`
        );
      })
      .catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        setUpdateError(msg);
        showNotice(msg);
      })
      .finally(() => setCheckingUpdate(false));
  }, [showNotice]);

  const handleInstallUpdate = useCallback(() => {
    if (!updateInfo?.downloadUrl || !updateInfo.assetName) return;
    setUpdateError(null);
    setUpdateProgress(1);
    void installAppUpdate({
      downloadUrl: updateInfo.downloadUrl,
      assetName: updateInfo.assetName,
      sha256Url: updateInfo.sha256Url,
      isInstaller: updateInfo.isInstaller,
    }).catch((err) => {
      const msg = err instanceof Error ? err.message : String(err);
      setUpdateProgress(null);
      setUpdateError(msg);
      showNotice(msg);
    });
  }, [updateInfo, showNotice]);

  const handleOpenRelease = useCallback(() => {
    const url =
      updateInfo?.releaseUrl ||
      "https://github.com/thimira20011/windows-dynamic-island/releases/latest";
    void openExternalUrl(url).catch((err) => showNotice(String(err)));
  }, [updateInfo, showNotice]);

  const handleOpenMeetingUrl = useCallback(
    (url: string) => {
      void openExternalUrl(url).catch((err) => showNotice(String(err)));
    },
    [showNotice]
  );

  const handleExportBackup = useCallback(() => {
    void exportProfileBackup()
      .then((path) => {
        if (path) showNotice("Settings backup exported");
      })
      .catch((err) => showNotice(err instanceof Error ? err.message : String(err)));
  }, [showNotice]);

  const handleImportBackup = useCallback(() => {
    void importProfileBackup()
      .then((res) => {
        if (!res) return;
        setSettings(res.settings);
        setPinnedApps(res.pinnedApps);
        showNotice("Settings backup restored");
      })
      .catch((err) => showNotice(err instanceof Error ? err.message : String(err)));
  }, [showNotice]);

  const browserDevProps = isTauriRuntime()
    ? {}
    : {
        onMouseEnter: () => setHovered(true),
        onMouseLeave: () => setHovered(false),
      };

  const anchorAlignClass =
    settings.anchor === "left"
      ? "justify-start pl-4"
      : settings.anchor === "right"
        ? "justify-end pr-4"
        : "justify-center";

  return (
    <div
      className={`flex h-full w-full items-start bg-transparent ${anchorAlignClass}`}
      style={{
        paddingTop: topOffset,
        transition: "padding-top 220ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    >
      <div
        ref={refs.shellRef}
        {...browserDevProps}
        onFocusCapture={(e) => {
          // Only activate keyboard focus for real text inputs — never range sliders or buttons.
          if (isKeyboardTextElement(e.target)) {
            setTypingFocus(true);
          }
        }}
        onBlurCapture={(e) => {
          if (isKeyboardTextElement(e.target)) {
            setTypingFocus(false);
          }
        }}
        className="relative flex flex-col items-center"
        style={{
          width: initialTotalW,
          height: renderH + waveH,
          filter: showShellShadow
            ? effectiveSurface === "frostedLight"
              ? "drop-shadow(0 12px 26px rgba(15, 23, 42, 0.22))"
              : "drop-shadow(0 14px 28px rgba(0, 0, 0, 0.44))"
            : "none",
        }}
      >
        {/* Dynamic Zero-Rerender SVG Silhouette (mounts Glass grain/specular layers only when needed) */}
        <svg
          ref={refs.svgRef}
          width={initialTotalW}
          height={renderH}
          viewBox={`0 0 ${initialTotalW} ${renderH}`}
          className="pointer-events-none absolute top-0 left-0 block"
          aria-hidden="true"
        >
          {isGlassSurface && (
            <defs>
              <linearGradient id="glassSpecular" x1="0%" y1="0%" x2="0%" y2="100%">
                <stop offset="0%" stopColor="var(--island-shell-specular)" />
                <stop offset="42%" stopColor="transparent" />
                <stop offset="100%" stopColor="var(--island-shell-rim)" />
              </linearGradient>
              {/* Zero-GPU-filter static frosted micro-grain texture (24x24 tiled dots) */}
              <pattern id="glassGrain" width="24" height="24" patternUnits="userSpaceOnUse">
                <circle cx="3" cy="5" r="0.65" fill="var(--island-shell-specular)" opacity="0.32" />
                <circle cx="14" cy="3" r="0.55" fill="var(--island-shell-rim)" opacity="0.24" />
                <circle cx="9" cy="15" r="0.6" fill="var(--island-shell-specular)" opacity="0.28" />
                <circle cx="20" cy="12" r="0.5" fill="var(--island-shell-rim)" opacity="0.22" />
                <circle cx="17" cy="21" r="0.65" fill="var(--island-shell-specular)" opacity="0.26" />
                <circle cx="5" cy="20" r="0.5" fill="var(--island-shell-rim)" opacity="0.2" />
              </pattern>
            </defs>
          )}
          <path
            ref={refs.fillPathRef}
            d={initialPath}
            fill="var(--island-shell)"
            fillOpacity={isGlassSurface && isOledDimmed && !isTucked ? 0.65 : 1}
            style={{ transition: "fill-opacity 500ms ease-out" }}
          />
          {isGlassSurface && (
            <>
              <path
                ref={refs.grainPathRef}
                d={initialPath}
                fill="url(#glassGrain)"
                opacity={!isTucked ? (isOledDimmed ? 0.22 : 0.55) : 0}
                style={{ transition: "opacity 500ms ease-out" }}
              />
              <path
                ref={refs.specPathRef}
                d={initialPath}
                fill="url(#glassSpecular)"
                opacity={!isTucked ? (isOledDimmed ? 0.16 : 0.44) : 0}
                style={{ transition: "opacity 500ms ease-out" }}
              />
            </>
          )}
          <path
            ref={refs.rimPathRef}
            d={initialPath}
            fill="none"
            stroke="var(--island-shell-rim)"
            strokeWidth="1"
            opacity={
              showCollapsedRim && !isTucked
                ? isOledDimmed
                  ? 0.22
                  : isFloatingPill && !isGlassSurface && !expanded
                    ? 0.65
                    : 1
                : 0
            }
            style={{ transition: "opacity 500ms ease-out" }}
          />
        </svg>

        {/* Clipped Inner Viewport with Dual Cross-Fading Compact & Expanded Layers */}
        <div
          ref={refs.innerRef}
          className="relative z-10 overflow-hidden"
          style={{
            width: renderW,
            height: renderH,
          }}
        >
          {/* Compact / Stealth / Tab-Dodged Layer */}
          <div
            ref={refs.compactLayerRef}
            className="absolute inset-0"
            style={{ opacity: expanded ? 0 : 1 }}
          >
            {isTucked ? (
              <div className="flex h-full w-full items-center justify-center">
                <span
                  className="h-[2px] w-11 rounded-full transition-colors duration-200"
                  style={{
                    backgroundColor:
                      activity.kind === "screenRecording"
                        ? "#f43f5e"
                        : activity.kind === "download"
                          ? "#34d399"
                          : hasHighPriorityActivity
                            ? accentHex
                            : "var(--island-text-secondary)",
                    opacity: hasHighPriorityActivity ? 0.85 : 0.3,
                  }}
                />
              </div>
            ) : (
              <div
                ref={compactWheelRef}
                onClick={() => {
                  setQuickMenuOpen(false);
                  setPinned(true);
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  setQuickMenuOpen((prev) => !prev);
                }}
                onMouseDown={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    e.stopPropagation();
                  }
                }}
                onAuxClick={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    e.stopPropagation();
                    handleTogglePlayPause();
                  }
                }}
                className="h-full w-full cursor-pointer"
                style={{
                  width: compactBaseW,
                  height: COMPACT_H,
                  transform: `scale(${scale})`,
                  transformOrigin: "top left",
                }}
              >
                <CompactPill
                  activity={activity}
                  media={media}
                  telemetry={telemetry}
                  weather={weather}
                  volumeHud={volumeHud}
                  statusHud={statusHud}
                  audioPeakRef={audioPeakRef}
                  micMuted={audio.micMuted}
                  keepAwakeActive={keepAwake.active}
                  useFahrenheit={settings.useFahrenheit}
                  character={settings.character}
                  accentHex={accentHex}
                  hovered={hovered}
                  activeLyric={activeLyric}
                  shelfCount={shelfItems.length}
                  showNetworkSpeed={settings.showNetworkSpeed}
                  oledDimmed={isOledDimmed}
                  paused={fullscreenHidden || isOledDimmed}
                  pixelShift={pixelShift}
                  onStopRecording={handleStopRecording}
                  onTogglePlayPause={handleTogglePlayPause}
                  onOpenMeetingUrl={handleOpenMeetingUrl}
                />
              </div>
            )}
          </div>

          {/* Expanded Multi-Tab Hub Layer (unmounted completely once collapsed to save memory/paint) */}
          {renderExpandedLayer && (
            <div
              ref={refs.expandedLayerRef}
              className="absolute top-0 left-0"
              style={{
                width: EXPANDED_W * scale,
                height: EXPANDED_H * scale,
                transformOrigin: "top center",
              }}
            >
              <div
                className="flex flex-col px-4 pt-3 pb-3.5"
                style={{
                  width: EXPANDED_W,
                  height: EXPANDED_H,
                  transform: `scale(${scale})`,
                  transformOrigin: "top left",
                }}
              >
                <HeaderNav
                  activeTab={activeTab}
                  pinned={pinned}
                  clipboardCount={clipboardCount}
                  shelfCount={shelfItems.length}
                  timerActive={timer.running || alertBanner !== null}
                  updateAvailable={updateInfo?.updateAvailable ?? false}
                  onSelectTab={setActiveTab}
                  onTogglePin={() => setPinned((p) => !p)}
                />

                {alertBanner && (
                  <div
                    className="tab-enter mb-2 flex items-center justify-between gap-2 rounded-[10px] px-3 py-1.5 text-[11.5px] font-semibold"
                    style={{
                      backgroundColor: "var(--island-badge-warn-bg)",
                      border: "1px solid var(--island-badge-warn-border)",
                      color: "var(--island-badge-warn-fg)",
                    }}
                  >
                    <span className="truncate">{alertBanner}</span>
                    <button
                      type="button"
                      onClick={() => {
                        setAlertBanner(null);
                        dismissTimerAlert();
                      }}
                      className="island-focus-ring shrink-0 cursor-pointer rounded-full px-2.5 py-0.5 text-[10.5px] font-bold transition-opacity hover:opacity-85"
                      style={{
                        backgroundColor: "var(--island-badge-warn-border)",
                        color: "var(--island-badge-warn-fg)",
                      }}
                    >
                      Dismiss
                    </button>
                  </div>
                )}

                {qrBanner && (
                  <div
                    className="tab-enter mb-2 flex items-center justify-between gap-2 rounded-xl px-3 py-1.5 text-[11.5px]"
                    style={{
                      backgroundColor: "var(--island-badge-info-bg)",
                      border: "1px solid var(--island-badge-info-border)",
                      color: "var(--island-badge-info-fg)",
                    }}
                  >
                    <span className="min-w-0 truncate font-medium">QR: {qrBanner.payload}</span>
                    <div className="flex shrink-0 items-center gap-1.5">
                      {qrBanner.isUrl && (
                        <button
                          type="button"
                          onClick={() => {
                            void openExternalUrl(qrBanner.payload).catch((e) =>
                              showNotice(String(e))
                            );
                            setQrBanner(null);
                          }}
                          className="island-focus-ring cursor-pointer rounded-full px-2.5 py-0.5 text-[10.5px] font-bold transition-opacity hover:opacity-85"
                          style={{
                            backgroundColor: "var(--island-accent-sky)",
                            color: "#ffffff",
                          }}
                        >
                          Open URL
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => setQrBanner(null)}
                        className="island-focus-ring cursor-pointer rounded-full px-2 py-0.5 text-[10.5px] font-semibold transition-colors hover:bg-[var(--island-surface-hover)]"
                        style={{
                          backgroundColor: "var(--island-surface-active)",
                          color: "var(--island-text-primary)",
                        }}
                      >
                        Dismiss
                      </button>
                    </div>
                  </div>
                )}

                <main className="relative flex-1 overflow-hidden">
                  <Suspense fallback={<TabLoadingFallback />}>
                    {activeTab === "home" && (
                      <HomeTab
                        media={media}
                        audio={audio}
                        telemetry={telemetry}
                        netDownHistory={netDownHistory}
                        netUpHistory={netUpHistory}
                        pinnedApps={pinnedApps}
                        homeTiles={settings.homeTiles}
                        isWindowsDark={isWindowsDark}
                        stopwatchRunning={stopwatch.running}
                        keepAwake={keepAwake}
                        accentHex={accentHex}
                        livePositionSecs={livePosSecs}
                        activeLyric={activeLyric}
                        showNetworkSpeed={settings.showNetworkSpeed}
                        isRecording={recording.active}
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
                        onToggleMicMute={handleToggleMicMute}
                        onSelectAudioDevice={(id) => setAudioDevice(id)}
                        onQuickAction={handleQuickAction}
                        onUpdateHomeTiles={(nextTiles: HomeTileId[]) =>
                          handleSettingsChange({ ...settings, homeTiles: nextTiles })
                        }
                        onPinApp={() => {
                          void pickAndPinApp().then((apps) => setPinnedApps(apps));
                        }}
                        onLaunchApp={(id) => {
                          void launchPinnedApp(id).catch((e) => showNotice(String(e)));
                        }}
                        onRemoveApp={(id) => {
                          void removePinnedApp(id).then((apps) => {
                            setPinnedApps(apps);
                            showNotice("App unpinned");
                          });
                        }}
                        onReorderApps={(orderedIds) => {
                          // Optimistically reorder immediately, then persist via SQLite transaction.
                          setPinnedApps((prev) => {
                            const byId = new Map(prev.map((a) => [a.id, a]));
                            return orderedIds
                              .map((id) => byId.get(id))
                              .filter((a): a is PinnedApp => a !== undefined);
                          });
                          void reorderPinnedApps(orderedIds)
                            .then((apps) => {
                              if (apps.length > 0) setPinnedApps(apps);
                            })
                            .catch((e) => showNotice(String(e)));
                        }}
                      />
                    )}
                    {activeTab === "clipboard" && (
                      <ClipboardTab
                        items={clipboard}
                        onPaste={handlePasteText}
                        onPasteImage={handlePasteImage}
                        onSaveImage={(id) => {
                          void saveClipboardImageFile(id)
                            .then(() => showNotice("Saved PNG to Pictures/Screenshots"))
                            .catch((e) => showNotice(String(e)));
                        }}
                        onSendImageToShelf={(id) => {
                          void sendClipboardImageToShelf(id)
                            .then((items) => {
                              setShelfItems(items);
                              showNotice("Image added to Shelf");
                            })
                            .catch((e) => showNotice(String(e)));
                        }}
                        onTogglePin={(id) => {
                          void toggleClipboardPin(id).then((next) => {
                            setClipboard(next);
                            setClipboardCount(next.length);
                          });
                        }}
                        onDelete={(id) => {
                          void deleteClipboardItem(id).then((next) => {
                            setClipboard(next);
                            setClipboardCount(next.length);
                          });
                        }}
                        onClearUnpinned={() => {
                          void clearUnpinnedClipboard().then((next) => {
                            setClipboard(next);
                            setClipboardCount(next.length);
                            showNotice("Cleared unpinned history");
                          });
                        }}
                      />
                    )}
                    {activeTab === "shelf" && (
                      <ShelfTab
                        items={shelfItems}
                        dragHover={shelfDragHover}
                        onPickFiles={() => {
                          void pickAndAddShelfFiles()
                            .then(setShelfItems)
                            .catch((e) => showNotice(String(e)));
                        }}
                        onStartDrag={(id) => {
                          void startShelfDrag(id).catch((e) => showNotice(String(e)));
                        }}
                        onReveal={(id) => {
                          void revealShelfItem(id).catch((e) => showNotice(String(e)));
                        }}
                        onCopyPath={(path) => {
                          void copyPlainText(path)
                            .then(() => showNotice("File path copied"))
                            .catch((e) => showNotice(String(e)));
                        }}
                        onRemove={(id) => {
                          void removeShelfItem(id).then(setShelfItems);
                        }}
                        onClear={() => {
                          void clearShelfItems().then((next) => {
                            setShelfItems(next);
                            showNotice("Shelf cleared");
                          });
                        }}
                      />
                    )}
                    {activeTab === "note" && (
                      <NoteTab
                        folders={noteFolders}
                        activeNote={activeNote}
                        reminders={reminders}
                        timer={timer}
                        stopwatch={stopwatch}
                        clockMode={noteClockMode}
                        onClockModeChange={setNoteClockMode}
                        onStopwatchToggle={handleStopwatchToggle}
                        onStopwatchLap={handleStopwatchLap}
                        onStopwatchReset={handleStopwatchReset}
                        onSelectFolder={(folderId) => {
                          void loadFolderNote(folderId).then(setActiveNote);
                        }}
                        onCreateFolder={(name) => {
                          void createNoteFolder(name)
                            .then((nextFolders) => {
                              setNoteFolders(nextFolders);
                              const created = nextFolders.find(
                                (f) => f.name.toLowerCase() === name.toLowerCase()
                              );
                              if (created) {
                                void loadFolderNote(created.id).then(setActiveNote);
                              }
                            })
                            .catch((e) => showNotice(String(e)));
                        }}
                        onDeleteFolder={(folderId) => {
                          void deleteNoteFolder(folderId).then((nextFolders) => {
                            setNoteFolders(nextFolders);
                            if (activeNote?.folderId === folderId && nextFolders[0]) {
                              void loadFolderNote(nextFolders[0].id).then(setActiveNote);
                            }
                          });
                        }}
                        onSaveNote={(id, titleText, contentText) => {
                          void saveNote(id, titleText, contentText).then(setActiveNote);
                        }}
                        onTimerStart={() => {
                          void timerStart().then(setTimer);
                        }}
                        onTimerPause={() => {
                          void timerPause().then(setTimer);
                        }}
                        onTimerAddMinute={(mins) => {
                          void timerAddMinute(mins).then(setTimer);
                        }}
                        onTimerReset={() => {
                          setAlertBanner(null);
                          void timerReset().then(setTimer);
                        }}
                        onTimerSetPreset={(mins) => {
                          setAlertBanner(null);
                          void timerSetPreset(mins).then(setTimer);
                        }}
                        onCreateReminder={async (input) => {
                          try {
                            const next = await createNaturalReminder(input);
                            setReminders(next);
                            showNotice("Reminder scheduled");
                            return true;
                          } catch (err) {
                            showNotice(err instanceof Error ? err.message : String(err));
                            return false;
                          }
                        }}
                        onToggleReminder={(id, completed) => {
                          setAlertBanner(null);
                          void toggleReminderDone(id, completed).then(setReminders);
                        }}
                        onSnoozeReminder={(id, mins) => {
                          setAlertBanner(null);
                          void snoozeReminder(id, mins).then((next) => {
                            setReminders(next);
                            showNotice(`Snoozed +${mins}m`);
                          });
                        }}
                        onDeleteReminder={(id) => {
                          void deleteReminder(id).then(setReminders);
                        }}
                        onNotice={showNotice}
                      />
                    )}
                    {activeTab === "textTools" && (
                      <TextToolsTab
                        latestClipText={clipboard[0]?.contentText ?? null}
                        onPasteIntoActive={handlePasteText}
                        onNotice={showNotice}
                      />
                    )}
                    {activeTab === "aiChat" && (
                      <AiChatTab
                        streamingThreadId={streamingThreadId}
                        streamingText={streamingText}
                        latestClipboard={clipboard[0] ?? null}
                        onStartStreaming={(tid) => {
                          setStreamingThreadId(tid);
                          setStreamingText("");
                        }}
                        onNotice={showNotice}
                      />
                    )}
                    {activeTab === "weather" && (
                      <WeatherTab
                        weather={weather}
                        useFahrenheit={settings.useFahrenheit}
                        onWeatherChange={setWeather}
                        onNotice={showNotice}
                      />
                    )}
                    {activeTab === "toggles" && (
                      <TogglesTab
                        audio={audio}
                        keepAwake={keepAwake}
                        autoKeepAwakeApps={settings.autoKeepAwakeApps}
                        onSetKeepAwake={handleSetKeepAwake}
                        onToggleAutoKeepAwake={(enabled) =>
                          handleSettingsChange({ ...settings, autoKeepAwakeApps: enabled })
                        }
                        onToggleMicMute={handleToggleMicMute}
                        onNotice={showNotice}
                      />
                    )}
                    {activeTab === "settings" && (
                      <SettingsTab
                        settings={settings}
                        monitors={monitors}
                        updateInfo={updateInfo}
                        checkingUpdate={checkingUpdate}
                        updateProgress={updateProgress}
                        updateError={updateError}
                        onChange={handleSettingsChange}
                        onCheckUpdate={handleCheckUpdate}
                        onInstallUpdate={handleInstallUpdate}
                        onOpenRelease={handleOpenRelease}
                        onExportBackup={handleExportBackup}
                        onImportBackup={handleImportBackup}
                        onQuit={quitApp}
                      />
                    )}
                  </Suspense>
                </main>

                {commandOpen && (
                  <Suspense fallback={null}>
                    <CommandBarModal
                      open={commandOpen}
                      onClose={() => {
                        setCommandOpen(false);
                        setTypingFocus(false);
                      }}
                      onExecuteSlash={handleSlashCommand}
                      onNotice={showNotice}
                    />
                  </Suspense>
                )}

                {notice && (
                  <div
                    role="status"
                    aria-live="polite"
                    className="tab-enter pointer-events-none absolute right-4 bottom-3 z-20 rounded-full px-3 py-1 text-[11px] font-medium shadow-lg"
                    style={{
                      backgroundColor: "var(--island-popover)",
                      color: "var(--island-text-primary)",
                      border: "1px solid var(--island-hairline)",
                    }}
                  >
                    {notice}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Compact Pill Right-Click Quick Action Bar (0 idle DOM when closed) */}
        {!expanded && !isTucked && quickMenuOpen && (
          <div
            role="menu"
            aria-label="Quick island actions"
            className="tab-enter relative z-20 mt-1.5 flex items-center gap-1 rounded-full px-1.5 py-1 shadow-xl"
            style={{
              backgroundColor: "var(--island-popover)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                handleToggleKeepAwake();
                setQuickMenuOpen(false);
              }}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2 py-1 text-[10.5px] font-semibold transition-colors hover:bg-[var(--island-surface-hover)]"
              style={{
                color: keepAwake.active ? "var(--island-warn)" : "var(--island-text-primary)",
              }}
              title="Toggle Keep Awake"
            >
              <Coffee className="h-3 w-3" />
              Awake
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                cycleAudioOutput();
                setQuickMenuOpen(false);
              }}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2 py-1 text-[10.5px] font-semibold text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
              title="Cycle Audio Output"
            >
              <Headphones className="h-3 w-3" />
              Audio
            </button>
            {audio.hasMic && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  handleToggleMicMute();
                  setQuickMenuOpen(false);
                }}
                className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2 py-1 text-[10.5px] font-semibold transition-colors hover:bg-[var(--island-surface-hover)]"
                style={{
                  color: audio.micMuted ? "var(--island-danger)" : "var(--island-text-primary)",
                }}
                title="Toggle Microphone Mute"
              >
                {audio.micMuted ? <MicOff className="h-3 w-3" /> : <Mic className="h-3 w-3" />}
                Mic
              </button>
            )}
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setQuickMenuOpen(false);
                setPinned(true);
              }}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2 py-1 text-[10.5px] font-semibold text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
              title="Pin Hub Open"
            >
              <Pin className="h-3 w-3" />
              Pin
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setQuickMenuOpen(false);
                setActiveTab("settings");
                setPinned(true);
              }}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full px-2 py-1 text-[10.5px] font-semibold text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
              title="Open Settings"
            >
              <Settings className="h-3 w-3" />
            </button>
          </div>
        )}

        {/* Live Album-Tinted Audio-Reactive Bottom Liquid Wave */}
        {waveActive && (
          <div
            className="pointer-events-none relative z-10 -mt-[2px]"
            style={{ width: Math.max(40, Math.round(targetBodyW - targetBottom)) }}
          >
            <LiquidWave
              width={Math.max(40, Math.round(targetBodyW - targetBottom))}
              active={waveActive}
              accentHex={accentHex}
              compact={!expanded}
              audioPeakRef={audioPeakRef}
            />
          </div>
        )}
      </div>
    </div>
  );
}
