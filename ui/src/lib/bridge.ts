import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  DEFAULT_SETTINGS,
  type BootstrapPayload,
  type HitRect,
  type IslandSettings,
  type MediaCommand,
  type MediaSnapshot,
  type MonitorDescriptor,
  type SystemTelemetry,
} from "../types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function browserPreviewBootstrap(): BootstrapPayload {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  const ss = String(now.getSeconds()).padStart(2, "0");
  return {
    settings: DEFAULT_SETTINGS,
    media: {
      title: "Midnight Drive",
      artist: "Neon Harbor",
      album: "Afterglow",
      sourceApp: "SPOTIFY",
      status: "playing",
      canPlayPause: true,
      canNext: true,
      canPrevious: true,
      artworkDataUrl: null,
      accentHex: "#e85d75",
    },
    telemetry: {
      cpuPercent: 18,
      ramUsedGb: 9.4,
      ramTotalGb: 16.0,
      ramPercent: 58,
      batteryPercent: 84,
      isCharging: false,
      timeShort: `${hh}:${mm}`,
      timeFull: `${hh}:${mm}:${ss}`,
      dateLabel: now.toLocaleDateString("en-US", {
        weekday: "short",
        month: "short",
        day: "numeric",
      }),
    },
    monitors: [
      {
        id: "DISPLAY1",
        name: "DISPLAY1 (Primary)",
        width: 1920,
        height: 1080,
        isPrimary: true,
      },
    ],
  };
}

export async function getBootstrapState(): Promise<BootstrapPayload> {
  if (!isTauriRuntime()) {
    return browserPreviewBootstrap();
  }
  return invoke<BootstrapPayload>("get_bootstrap_state");
}

export async function updateSettings(settings: IslandSettings): Promise<IslandSettings> {
  if (!isTauriRuntime()) {
    return settings;
  }
  return invoke<IslandSettings>("update_settings", { settings });
}

export function setHitRegion(rect: HitRect): void {
  if (!isTauriRuntime()) return;
  void invoke("set_hit_region", { rect });
}

export function setTypingFocus(active: boolean): void {
  if (!isTauriRuntime()) return;
  void invoke("set_typing_focus", { active });
}

export function sendMediaCommand(command: MediaCommand): void {
  if (!isTauriRuntime()) return;
  void invoke("send_media_command", { command });
}

export async function getMonitors(): Promise<MonitorDescriptor[]> {
  if (!isTauriRuntime()) {
    return browserPreviewBootstrap().monitors;
  }
  return invoke<MonitorDescriptor[]>("get_monitors");
}

export function quitApp(): void {
  if (!isTauriRuntime()) return;
  void invoke("quit_app");
}

export interface IslandEventHandlers {
  onHoverChange: (hovered: boolean) => void;
  onMediaUpdate: (media: MediaSnapshot) => void;
  onTelemetryUpdate: (telemetry: SystemTelemetry) => void;
  onSettingsUpdate: (settings: IslandSettings) => void;
  onTrayAction: (action: "togglePin" | "openSettings") => void;
}

export async function subscribeIslandEvents(
  handlers: IslandEventHandlers
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }

  const unlisteners = await Promise.all([
    listen<boolean>("island://cursor-hover", (e) => handlers.onHoverChange(e.payload)),
    listen<MediaSnapshot>("island://media-update", (e) => handlers.onMediaUpdate(e.payload)),
    listen<SystemTelemetry>("island://telemetry-update", (e) =>
      handlers.onTelemetryUpdate(e.payload)
    ),
    listen<IslandSettings>("island://settings-update", (e) =>
      handlers.onSettingsUpdate(e.payload)
    ),
    listen<"togglePin" | "openSettings">("island://tray-action", (e) =>
      handlers.onTrayAction(e.payload)
    ),
  ]);

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
