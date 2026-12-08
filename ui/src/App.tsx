import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AiChatTab } from "./components/AiChatTab";
import { ClipboardTab } from "./components/ClipboardTab";
import { CommandBarModal } from "./components/CommandBarModal";
import { CompactPill } from "./components/CompactPill";
import { HeaderNav } from "./components/HeaderNav";
import { HomeTab, type QuickActionId } from "./components/HomeTab";
import { LiquidWave } from "./components/LiquidWave";
import { NoteTab } from "./components/NoteTab";
import { SettingsTab } from "./components/SettingsTab";
import { ShelfTab } from "./components/ShelfTab";
import { TextToolsTab } from "./components/TextToolsTab";
import { TogglesTab } from "./components/TogglesTab";
import { WeatherTab } from "./components/WeatherTab";
import {
  checkForUpdates,
  clearShelfItems,
  clearUnpinnedClipboard,
  createNaturalReminder,
  createNoteFolder,
  deleteClipboardItem,
  deleteNoteFolder,
  deleteReminder,
  dismissTimerAlert,
  getBootstrapState,
  getSyncedLyrics,
  getWeatherForecast,
  installAppUpdate,
  isTauriRuntime,
  launchPinnedApp,
  loadFolderNote,
  openExternalUrl,
  pasteClipboardImage,
  pasteClipboardItem,
  pickAndAddShelfFiles,
  pickAndPinApp,
  quitApp,
  refreshAudio,
  removePinnedApp,
  removeShelfItem,
  revealShelfItem,
  saveNote,
  sendMediaCommand,
  setAudioDevice,
  setAudioVolume,
  setHitRegion,
  setTypingFocus,
  setWindowsDarkMode,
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
  toggleReminderDone,
  updateSettings,
} from "./lib/bridge";
import { createSpring, isSpringSettled, stepSpring } from "./lib/liquidSpring";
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
  type NoteFolder,
  type NoteItem,
  type PinnedApp,
  type QrScanResult,
  type RecordingStatus,
  type ReminderItem,
  type ShelfItem,
  type SystemTelemetry,
  type TabId,
  type TimerSnapshot,
  type UpdateInfo,
  type WeatherSnapshot,
} from "./types";

const CANVAS_WIDTH = 840;
const HOVER_LEAVE_GRACE_MS = 180;

const COMPACT_IDLE_W = 216;
const COMPACT_IDLE_NET_W = 296;
const COMPACT_IDLE_NET_SHELF_W = 324;
const COMPACT_ACTIVE_W = 304;
const COMPACT_H = 38;
const STEALTH_W = 112;
const STEALTH_H = 6;
const EXPANDED_W = 688;
const EXPANDED_H = 358;

const PIXEL_SHIFT_ORBIT: ReadonlyArray<{ x: number; y: number }> = [
  { x: 0, y: 0 },
  { x: 2, y: 0 },
  { x: 2, y: 1 },
  { x: 0, y: 1 },
  { x: -2, y: 1 },
  { x: -2, y: 0 },
];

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

export function App() {
  const [settings, setSettings] = useState<IslandSettings>(DEFAULT_SETTINGS);
  const [media, setMedia] = useState<MediaSnapshot>(EMPTY_MEDIA);
  const [audio, setAudio] = useState<AudioState>(EMPTY_AUDIO);
  const [activity, setActivity] = useState<Activity>({ kind: "idle" });
  const [telemetry, setTelemetry] = useState<SystemTelemetry>(EMPTY_TELEMETRY);
  const [clipboard, setClipboard] = useState<ClipboardItem[]>([]);
  const [pinnedApps, setPinnedApps] = useState<PinnedApp[]>([]);
  const [shelfItems, setShelfItems] = useState<ShelfItem[]>([]);
  const [shelfDragHover, setShelfDragHover] = useState(false);
  const [noteFolders, setNoteFolders] = useState<NoteFolder[]>([]);
  const [activeNote, setActiveNote] = useState<NoteItem | null>(null);
  const [reminders, setReminders] = useState<ReminderItem[]>([]);
  const [timer, setTimer] = useState<TimerSnapshot>(EMPTY_TIMER);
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
  const [monitors, setMonitors] = useState<MonitorDescriptor[]>([]);
  const [lyrics, setLyrics] = useState<LyricLine[]>([]);
  const [livePosSecs, setLivePosSecs] = useState(0);

  const audioPeakRef = useRef<number>(0);

  const [hovered, setHovered] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [renderExpandedLayer, setRenderExpandedLayer] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [activeTab, setActiveTab] = useState<TabId>("home");
  const [notice, setNotice] = useState<string | null>(null);
  const [isOledIdle, setIsOledIdle] = useState(false);
  const [shiftStep, setShiftStep] = useState(0);

  const leaveTimerRef = useRef<number | null>(null);
  const noticeTimerRef = useRef<number | null>(null);

  // Zero-rerender spring morph DOM refs
  const shellRef = useRef<HTMLDivElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const fillPathRef = useRef<SVGPathElement | null>(null);
  const specPathRef = useRef<SVGPathElement | null>(null);
  const rimPathRef = useRef<SVGPathElement | null>(null);
  const innerRef = useRef<HTMLDivElement | null>(null);
  const compactLayerRef = useRef<HTMLDivElement | null>(null);
  const expandedLayerRef = useRef<HTMLDivElement | null>(null);

  const springsRef = useRef({
    w: createSpring(COMPACT_IDLE_W, 0.1, 0.8),
    h: createSpring(COMPACT_H, 0.1, 0.8),
    shoulderR: createSpring(13, 0.05, 0.4),
    bottomR: createSpring(18, 0.05, 0.4),
    expandT: createSpring(0, 0.002, 0.01),
    rafId: 0,
  });

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => setNotice(null), 2200);
  }, []);

  const hasMediaSession =
    (media.status === "playing" || media.status === "paused") &&
    (media.title.length > 0 || media.artist.length > 0);

  // Keep cover-art dominant accent color across both Playing & Paused sessions.
  const accentHex = useMemo(() => {
    if (media.accentHex && hasMediaSession) {
      return media.accentHex;
    }
    return settings.surface === "frostedLight" ? "#d94660" : "#e85d75";
  }, [media.accentHex, hasMediaSession, settings.surface]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
    document.documentElement.setAttribute("data-surface", settings.surface);
    document.documentElement.style.setProperty("--island-accent-dynamic", accentHex);
    document.documentElement.style.setProperty(
      "--island-glass-opacity",
      String(Math.max(0.25, Math.min(0.96, settings.glassOpacity ?? 0.74)))
    );
  }, [settings.theme, settings.surface, settings.glassOpacity, accentHex]);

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
      setShelfItems(data.shelfItems);
      setNoteFolders(data.noteFolders);
      setActiveNote(data.activeNote);
      setReminders(data.reminders);
      setTimer(data.timer);
      setRecording(data.recording);
      setMonitors(data.monitors);
      setLivePosSecs(data.media.positionSecs);
    });

    // Silently warm cached weather snapshot & check GitHub Releases once after startup.
    void getWeatherForecast(false)
      .then((snap) => {
        if (active) setWeather(snap);
      })
      .catch(() => {});

    const updateTimer = window.setTimeout(() => {
      void checkForUpdates()
        .then((info) => {
          if (active) setUpdateInfo(info);
        })
        .catch(() => {});
    }, 4500);

    let cleanup: (() => void) | null = null;
    void subscribeIslandEvents({
      onHoverChange: (isOver) => setHovered(isOver),
      onMediaUpdate: (nextMedia) => {
        setMedia(nextMedia);
        setLivePosSecs(nextMedia.positionSecs);
      },
      onAudioUpdate: (nextAudio) => setAudio(nextAudio),
      onActivityUpdate: (nextActivity) => setActivity(nextActivity),
      onTelemetryUpdate: (nextTelemetry) => {
        setTelemetry(nextTelemetry);
        setNetDownHistory((prev) => [...prev.slice(-23), nextTelemetry.netDownBps]);
        setNetUpHistory((prev) => [...prev.slice(-23), nextTelemetry.netUpBps]);
      },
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
    }).then((unlisten) => {
      if (active) cleanup = unlisten;
      else unlisten();
    });

    return () => {
      active = false;
      window.clearTimeout(updateTimer);
      cleanup?.();
    };
  }, []);

  // Fetch synced lyrics once per track identity (cached permanently in SQLite).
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
  }, [
    media.title,
    media.artist,
    media.album,
    media.durationSecs,
    media.status,
    settings.syncedLyricsEnabled,
  ]);

  // Lightweight 1 Hz playback position interpolation ONLY while playing.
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

  useEffect(() => {
    if (expanded) refreshAudio();
  }, [expanded]);

  useEffect(() => {
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
    if (pinned || hovered || shelfDragHover) {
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
  }, [hovered, pinned, shelfDragHover]);

  const hasHighPriorityActivity =
    activity.kind === "download" ||
    activity.kind === "agentAttention" ||
    activity.kind === "privacy" ||
    activity.kind === "screenRecording" ||
    activity.kind === "timerRunning" ||
    activity.kind === "timerAlert" ||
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

  useEffect(() => {
    if (!settings.oledCare.enabled || !settings.oledCare.pixelShift || expanded) {
      return;
    }
    const id = window.setInterval(() => {
      setShiftStep((prev) => (prev + 1) % PIXEL_SHIFT_ORBIT.length);
    }, 60_000);
    return () => window.clearInterval(id);
  }, [settings.oledCare.enabled, settings.oledCare.pixelShift, expanded]);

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
  const targetShoulder = isStealthCollapsed ? 6 : expanded ? 18 : 13;
  const targetBottom = isStealthCollapsed ? 4 : expanded ? 24 : 18;
  const compactBaseW = hasHighPriorityActivity
    ? COMPACT_ACTIVE_W
    : settings.showNetworkSpeed
      ? shelfItems.length > 0
        ? COMPACT_IDLE_NET_SHELF_W
        : COMPACT_IDLE_NET_W
      : COMPACT_IDLE_W;
  const targetBodyW =
    (expanded ? EXPANDED_W : isStealthCollapsed ? STEALTH_W : compactBaseW) * scale;
  const targetBodyH =
    (expanded ? EXPANDED_H : isStealthCollapsed ? STEALTH_H : COMPACT_H) * scale;

  const waveActive =
    settings.liquidWaveEnabled && media.status === "playing" && !isStealthCollapsed;
  const waveH = waveActive ? (expanded ? 14 : 10) : 0;

  // Report live target hit-test region to Win32 overlay worker.
  useEffect(() => {
    const totalW = Math.round(targetBodyW + targetShoulder * 2);
    const x = (CANVAS_WIDTH - totalW) * 0.5;
    setHitRegion({
      x,
      y: 0,
      width: totalW,
      height: Math.max(isStealthCollapsed ? 22 : Math.round(targetBodyH), Math.round(targetBodyH) + waveH),
    });
  }, [targetBodyW, targetBodyH, targetShoulder, waveH, isStealthCollapsed]);

  // 60-240 Hz Zero-Rerender Fluid Liquid Spring Morph Engine (0% CPU once settled!).
  useEffect(() => {
    const sp = springsRef.current;
    sp.w.target = targetBodyW;
    sp.h.target = targetBodyH;
    sp.shoulderR.target = targetShoulder;
    sp.bottomR.target = targetBottom;
    sp.expandT.target = expanded ? 1 : 0;

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const isOpening = expanded;
    const stiffness = isOpening ? 310 : 380;
    const damping = isOpening ? 24.8 : 34.5;

    const applyToDom = () => {
      const curW = Math.max(60, sp.w.value);
      const curH = Math.max(4, sp.h.value);
      const curShoulder = Math.max(2, sp.shoulderR.value);
      const curBottom = Math.max(2, sp.bottomR.value);
      const totalW = curW + curShoulder * 2;
      const d = buildTopNotchPath(curW, curH, curShoulder, curBottom);

      if (shellRef.current) {
        shellRef.current.style.width = `${totalW.toFixed(2)}px`;
        shellRef.current.style.height = `${(curH + waveH).toFixed(2)}px`;
      }
      if (svgRef.current) {
        svgRef.current.setAttribute("width", totalW.toFixed(2));
        svgRef.current.setAttribute("height", curH.toFixed(2));
        svgRef.current.setAttribute("viewBox", `0 0 ${totalW.toFixed(2)} ${curH.toFixed(2)}`);
      }
      if (fillPathRef.current) fillPathRef.current.setAttribute("d", d);
      if (specPathRef.current) specPathRef.current.setAttribute("d", d);
      if (rimPathRef.current) rimPathRef.current.setAttribute("d", d);
      if (innerRef.current) {
        innerRef.current.style.width = `${curW.toFixed(2)}px`;
        innerRef.current.style.height = `${curH.toFixed(2)}px`;
      }

      const t = Math.max(0, Math.min(1, sp.expandT.value));
      const compactAlpha = Math.max(0, Math.min(1, 1 - t * 2.5));
      const expandedAlpha = Math.max(0, Math.min(1, (t - 0.25) / 0.75));

      if (compactLayerRef.current) {
        compactLayerRef.current.style.opacity = compactAlpha.toFixed(3);
        compactLayerRef.current.style.pointerEvents = compactAlpha > 0.3 ? "auto" : "none";
      }
      if (expandedLayerRef.current) {
        expandedLayerRef.current.style.opacity = expandedAlpha.toFixed(3);
        expandedLayerRef.current.style.pointerEvents = expandedAlpha > 0.35 ? "auto" : "none";
        const lift = (1 - expandedAlpha) * -5;
        const sc = 0.965 + 0.035 * expandedAlpha;
        expandedLayerRef.current.style.transform = `translate3d(0, ${lift.toFixed(2)}px, 0) scale(${sc.toFixed(4)})`;
      }
    };

    if (reducedMotion) {
      sp.w.value = sp.w.target;
      sp.h.value = sp.h.target;
      sp.shoulderR.value = sp.shoulderR.target;
      sp.bottomR.value = sp.bottomR.target;
      sp.expandT.value = sp.expandT.target;
      applyToDom();
      if (!expanded) setRenderExpandedLayer(false);
      return;
    }

    if (sp.rafId) cancelAnimationFrame(sp.rafId);
    let lastTime = performance.now();

    const frame = (now: number) => {
      const dt = (now - lastTime) / 1000;
      lastTime = now;

      const s1 = stepSpring(sp.w, dt, stiffness, damping);
      const s2 = stepSpring(sp.h, dt, stiffness, damping);
      const s3 = stepSpring(sp.shoulderR, dt, stiffness, damping);
      const s4 = stepSpring(sp.bottomR, dt, stiffness, damping);
      const s5 = stepSpring(sp.expandT, dt, stiffness, damping);

      applyToDom();

      if (s1 && s2 && s3 && s4 && s5) {
        sp.rafId = 0;
        if (!expanded && isSpringSettled(sp.expandT)) {
          setRenderExpandedLayer(false);
        }
        return;
      }
      sp.rafId = requestAnimationFrame(frame);
    };

    sp.rafId = requestAnimationFrame(frame);
    return () => {
      if (sp.rafId) {
        cancelAnimationFrame(sp.rafId);
        sp.rafId = 0;
      }
    };
  }, [targetBodyW, targetBodyH, targetShoulder, targetBottom, expanded, waveH]);

  const isGlassSurface = settings.surface !== "oledBlack";
  const showCollapsedRim = !settings.oledCare.enabled || expanded || isGlassSurface;

  const handleSettingsChange = useCallback((next: IslandSettings) => {
    setSettings(next);
    void updateSettings(next);
  }, []);

  const handleMediaCommand = useCallback((cmd: MediaCommand) => {
    sendMediaCommand(cmd);
  }, []);

  const handleSeekMedia = useCallback((positionSecs: number) => {
    const clamped = Math.max(0, Math.round(positionSecs));
    setLivePosSecs(clamped);
    setMedia((prev) => ({
      ...prev,
      positionSecs: clamped,
      sampledAtMs: Date.now(),
    }));
    sendMediaCommand({ action: "seek", positionSecs: clamped });
  }, []);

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
    [recording.active, showNotice]
  );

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
    [handleQuickAction, showNotice]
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
    void checkForUpdates()
      .then((info) => {
        setUpdateInfo(info);
        showNotice(
          info.updateAvailable
            ? `Update v${info.latestVersion} available!`
            : `Up to date (v${info.currentVersion})`
        );
      })
      .catch((err) => showNotice(String(err)))
      .finally(() => setCheckingUpdate(false));
  }, [showNotice]);

  const handleInstallUpdate = useCallback(() => {
    if (!updateInfo?.downloadUrl || !updateInfo.assetName) return;
    setUpdateProgress(1);
    void installAppUpdate({
      downloadUrl: updateInfo.downloadUrl,
      assetName: updateInfo.assetName,
      isInstaller: updateInfo.isInstaller,
    }).catch((err) => {
      setUpdateProgress(null);
      showNotice(String(err));
    });
  }, [updateInfo, showNotice]);

  const browserDevProps = isTauriRuntime()
    ? {}
    : {
        onMouseEnter: () => setHovered(true),
        onMouseLeave: () => setHovered(false),
      };

  const spNow = springsRef.current;
  const renderW = Math.max(60, spNow.w.value);
  const renderH = Math.max(4, spNow.h.value);
  const renderShoulder = Math.max(2, spNow.shoulderR.value);
  const renderBottom = Math.max(2, spNow.bottomR.value);
  const initialTotalW = renderW + renderShoulder * 2;
  const initialPath = buildTopNotchPath(renderW, renderH, renderShoulder, renderBottom);

  return (
    <div className="flex h-full w-full items-start justify-center bg-transparent">
      <div
        ref={shellRef}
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
        className="relative flex flex-col items-center will-change-[width,height]"
        style={{
          width: initialTotalW,
          height: renderH + waveH,
          filter: isStealthCollapsed
            ? "none"
            : "drop-shadow(0 14px 28px rgba(0, 0, 0, 0.4))",
        }}
      >
        {/* Dynamic Zero-Rerender Concave Notch SVG Silhouette */}
        <svg
          ref={svgRef}
          width={initialTotalW}
          height={renderH}
          viewBox={`0 0 ${initialTotalW} ${renderH}`}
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
          <path ref={fillPathRef} d={initialPath} fill="var(--island-shell)" />
          <path
            ref={specPathRef}
            d={initialPath}
            fill="url(#glassSpecular)"
            opacity={isGlassSurface && !isStealthCollapsed ? 0.42 : 0}
          />
          <path
            ref={rimPathRef}
            d={initialPath}
            fill="none"
            stroke="var(--island-shell-rim)"
            strokeWidth="1"
            opacity={showCollapsedRim && !isStealthCollapsed ? 1 : 0}
          />
        </svg>

        {/* Clipped Inner Viewport with Dual Cross-Fading Compact & Expanded Layers */}
        <div
          ref={innerRef}
          className="relative z-10 overflow-hidden"
          style={{
            width: renderW,
            height: renderH,
          }}
        >
          {/* Compact / Stealth Layer */}
          <div
            ref={compactLayerRef}
            className="absolute inset-0 will-change-[opacity]"
            style={{ opacity: expanded ? 0 : 1 }}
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
                onClick={() => setPinned(true)}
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
                  character={settings.character}
                  accentHex={accentHex}
                  hovered={hovered}
                  activeLyric={activeLyric}
                  shelfCount={shelfItems.length}
                  showNetworkSpeed={settings.showNetworkSpeed}
                  oledDimmed={isOledDimmed}
                  pixelShift={
                    settings.oledCare.enabled && settings.oledCare.pixelShift
                      ? PIXEL_SHIFT_ORBIT[shiftStep]
                      : PIXEL_SHIFT_ORBIT[0]
                  }
                  onStopRecording={() => {
                    void stopScreenRecording().then(setRecording);
                  }}
                />
              </div>
            )}
          </div>

          {/* Expanded Multi-Tab Hub Layer (unmounted completely once collapsed to save memory/paint) */}
          {renderExpandedLayer && (
            <div
              ref={expandedLayerRef}
              className="absolute top-0 left-0 will-change-[opacity,transform]"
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
                  clipboardCount={clipboard.length}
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
                      backgroundColor: "rgba(251, 191, 36, 0.16)",
                      border: "1px solid rgba(251, 191, 36, 0.35)",
                      color: "#fcd34d",
                    }}
                  >
                    <span className="truncate">{alertBanner}</span>
                    <button
                      type="button"
                      onClick={() => {
                        setAlertBanner(null);
                        dismissTimerAlert();
                      }}
                      className="shrink-0 cursor-pointer rounded-full bg-amber-400/20 px-2.5 py-0.5 text-[10.5px] font-bold text-amber-200 hover:bg-amber-400/30"
                    >
                      Dismiss
                    </button>
                  </div>
                )}

                {qrBanner && (
                  <div className="mb-2 flex items-center justify-between gap-2 rounded-xl border border-sky-400/35 bg-sky-500/12 px-3 py-1.5 text-[11.5px] text-sky-200">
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
                          className="cursor-pointer rounded-full bg-sky-400/25 px-2.5 py-0.5 text-[10.5px] font-bold text-sky-100 hover:bg-sky-400/35"
                        >
                          Open URL
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => setQrBanner(null)}
                        className="cursor-pointer rounded-full bg-white/10 px-2 py-0.5 text-[10.5px] font-semibold text-white/75 hover:bg-white/20"
                      >
                        Dismiss
                      </button>
                    </div>
                  </div>
                )}

                <main className="relative flex-1 overflow-hidden">
                  {activeTab === "home" && (
                    <HomeTab
                      media={media}
                      audio={audio}
                      telemetry={telemetry}
                      netDownHistory={netDownHistory}
                      netUpHistory={netUpHistory}
                      pinnedApps={pinnedApps}
                      accentHex={accentHex}
                      livePositionSecs={livePosSecs}
                      activeLyric={activeLyric}
                      showNetworkSpeed={settings.showNetworkSpeed}
                      isRecording={recording.active}
                      onMediaCommand={handleMediaCommand}
                      onSeekMedia={handleSeekMedia}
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
                      onQuickAction={handleQuickAction}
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
                    />
                  )}
                  {activeTab === "clipboard" && (
                    <ClipboardTab
                      items={clipboard}
                      onPaste={handlePasteText}
                      onPasteImage={handlePasteImage}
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
                        void navigator.clipboard.writeText(path);
                        showNotice("File path copied");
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
                      onWeatherChange={setWeather}
                      onNotice={showNotice}
                    />
                  )}
                  {activeTab === "toggles" && <TogglesTab onNotice={showNotice} />}
                  {activeTab === "settings" && (
                    <SettingsTab
                      settings={settings}
                      monitors={monitors}
                      updateInfo={updateInfo}
                      checkingUpdate={checkingUpdate}
                      updateProgress={updateProgress}
                      onChange={handleSettingsChange}
                      onCheckUpdate={handleCheckUpdate}
                      onInstallUpdate={handleInstallUpdate}
                      onQuit={quitApp}
                    />
                  )}
                </main>

                <CommandBarModal
                  open={commandOpen}
                  onClose={() => {
                    setCommandOpen(false);
                    setTypingFocus(false);
                  }}
                  onExecuteSlash={handleSlashCommand}
                  onNotice={showNotice}
                />

                {notice && (
                  <div
                    className="tab-enter pointer-events-none absolute right-4 bottom-3 z-20 rounded-full px-3 py-1 text-[11px] font-medium shadow-lg"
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
            </div>
          )}
        </div>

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
