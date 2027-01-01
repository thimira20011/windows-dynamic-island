import {
  BatteryMedium,
  Bluetooth,
  BluetoothOff,
  Coffee,
  ExternalLink,
  Mic,
  MicOff,
  Moon,
  RefreshCw,
  Shield,
  ShieldCheck,
  Sun,
  SunMedium,
  Wifi,
  WifiOff,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  getQuickToggles,
  openVpnSettings,
  setDisplayBrightness,
  setQuickRadio,
  setWindowsDarkMode,
} from "../lib/bridge";
import type { AudioState, KeepAwakeSnapshot, QuickTogglesState } from "../types";
import { FluidSlider } from "./FluidSlider";

interface TogglesTabProps {
  audio: AudioState;
  keepAwake: KeepAwakeSnapshot;
  autoKeepAwakeApps: boolean;
  onSetKeepAwake: (active: boolean, durationMins: number | null) => void;
  onToggleAutoKeepAwake: (enabled: boolean) => void;
  onToggleMicMute: () => void;
  onNotice: (msg: string) => void;
}

const AWAKE_PRESETS: ReadonlyArray<{ mins: number | null; label: string }> = [
  { mins: null, label: "∞" },
  { mins: 30, label: "30m" },
  { mins: 60, label: "1h" },
  { mins: 120, label: "2h" },
];

function formatAwakeRemaining(snap: KeepAwakeSnapshot): string {
  if (!snap.active) return "Off";
  if (snap.autoApp) return `Auto · ${snap.autoApp}`;
  if (snap.remainingSecs === null) return "Indefinite";
  const mins = Math.ceil(snap.remainingSecs / 60);
  if (mins >= 60) {
    const h = Math.floor(mins / 60);
    const m = mins % 60;
    return m > 0 ? `${h}h ${m}m left` : `${h}h left`;
  }
  return `${Math.max(1, mins)}m left`;
}

export function TogglesTab({
  audio,
  keepAwake,
  autoKeepAwakeApps,
  onSetKeepAwake,
  onToggleAutoKeepAwake,
  onToggleMicMute,
  onNotice,
}: TogglesTabProps) {
  const [state, setState] = useState<QuickTogglesState | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [brightnessDraft, setBrightnessDraft] = useState<number>(80);

  const load = useCallback(() => {
    setBusy("refresh");
    void getQuickToggles()
      .then((next) => {
        setState(next);
        setBrightnessDraft(next.brightnessPercent);
      })
      .catch((e) => onNotice(String(e)))
      .finally(() => setBusy(null));
  }, [onNotice]);

  useEffect(() => {
    load();
  }, [load]);

  const toggleRadio = (kind: "wifi" | "bluetooth", next: boolean) => {
    setBusy(kind);
    void setQuickRadio(kind, next)
      .then((updated) => {
        setState(updated);
        onNotice(`${kind === "wifi" ? "Wi-Fi" : "Bluetooth"} turned ${next ? "on" : "off"}`);
      })
      .catch((e) => onNotice(String(e)))
      .finally(() => setBusy(null));
  };

  const toggleTheme = (dark: boolean) => {
    setBusy("theme");
    void setWindowsDarkMode(dark)
      .then((updated) => {
        setState(updated);
        onNotice(`Windows set to ${dark ? "Dark" : "Light"} Mode`);
      })
      .catch((e) => onNotice(String(e)))
      .finally(() => setBusy(null));
  };

  return (
    <div className="tab-enter island-scroll flex h-full flex-col gap-2 overflow-y-auto pr-0.5">
      {/* Header row */}
      <div className="flex items-center justify-between px-0.5">
        <span className="text-[11px] font-semibold tracking-[0.06em] text-[var(--island-text-muted)] uppercase">
          System Quick Toggles
        </span>
        <div className="flex items-center gap-1.5">
          {audio.hasMic && (
            <button
              type="button"
              onClick={onToggleMicMute}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-semibold transition-colors hover:opacity-90 active:scale-[0.97]"
              style={{
                backgroundColor: audio.micMuted
                  ? "var(--island-badge-danger-bg)"
                  : "var(--island-surface)",
                border: audio.micMuted
                  ? "1px solid var(--island-badge-danger-border)"
                  : "1px solid var(--island-hairline)",
                color: audio.micMuted
                  ? "var(--island-badge-danger-fg)"
                  : "var(--island-text-secondary)",
              }}
              title={audio.micMuted ? "Unmute system microphone" : "Mute system microphone"}
            >
              {audio.micMuted ? <MicOff className="h-3 w-3" /> : <Mic className="h-3 w-3" />}
              {audio.micMuted ? "Mic Muted" : "Mic Live"}
            </button>
          )}
          <button
            type="button"
            onClick={load}
            disabled={busy !== null}
            className="inline-flex cursor-pointer items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] disabled:opacity-40"
          >
            <RefreshCw className={`h-3 w-3 ${busy === "refresh" ? "animate-spin" : ""}`} />
            Refresh
          </button>
        </div>
      </div>

      {/* 2x2 Primary Hardware Toggles Grid */}
      <div className="grid grid-cols-2 gap-2">
        {/* Wi-Fi */}
        <button
          type="button"
          disabled={!state?.wifiAvailable || busy !== null}
          onClick={() => state && toggleRadio("wifi", !state.wifiEnabled)}
          className="flex h-[60px] cursor-pointer items-center justify-between rounded-[14px] px-3 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98] disabled:cursor-default disabled:opacity-45"
          style={{
            backgroundColor: state?.wifiEnabled
              ? "var(--island-badge-info-bg)"
              : "var(--island-surface)",
            border: state?.wifiEnabled
              ? "1px solid var(--island-badge-info-border)"
              : "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.wifiEnabled
                  ? "var(--island-badge-info-bg)"
                  : "var(--island-surface-active)",
                color: state?.wifiEnabled
                  ? "var(--island-accent-sky)"
                  : "var(--island-text-secondary)",
              }}
            >
              {state?.wifiEnabled ? <Wifi className="h-4 w-4" /> : <WifiOff className="h-4 w-4" />}
            </span>
            <div>
              <div className="text-[13px] font-semibold text-[var(--island-text-primary)]">
                Wi-Fi
              </div>
              <div className="text-[11px] text-[var(--island-text-secondary)]">
                {!state
                  ? "Checking..."
                  : !state.wifiAvailable
                    ? "Unavailable"
                    : state.wifiEnabled
                      ? "Connected / On"
                      : "Off"}
              </div>
            </div>
          </div>
          <span
            className="h-2 w-2 rounded-full"
            style={{
              backgroundColor: state?.wifiEnabled
                ? "var(--island-accent-sky)"
                : "var(--island-track)",
            }}
          />
        </button>

        {/* Bluetooth */}
        <button
          type="button"
          disabled={!state?.bluetoothAvailable || busy !== null}
          onClick={() => state && toggleRadio("bluetooth", !state.bluetoothEnabled)}
          className="island-focus-ring flex h-[60px] cursor-pointer items-center justify-between rounded-[14px] px-3 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98] disabled:cursor-default disabled:opacity-45"
          style={{
            backgroundColor: state?.bluetoothEnabled
              ? "color-mix(in srgb, var(--island-accent-indigo) 13%, transparent)"
              : "var(--island-surface)",
            border: state?.bluetoothEnabled
              ? "1px solid color-mix(in srgb, var(--island-accent-indigo) 38%, transparent)"
              : "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.bluetoothEnabled
                  ? "color-mix(in srgb, var(--island-accent-indigo) 20%, transparent)"
                  : "var(--island-surface-active)",
                color: state?.bluetoothEnabled
                  ? "var(--island-accent-indigo)"
                  : "var(--island-text-secondary)",
              }}
            >
              {state?.bluetoothEnabled ? (
                <Bluetooth className="h-4 w-4" />
              ) : (
                <BluetoothOff className="h-4 w-4" />
              )}
            </span>
            <div>
              <div className="text-[13px] font-semibold text-[var(--island-text-primary)]">
                Bluetooth
              </div>
              <div className="text-[11px] text-[var(--island-text-secondary)]">
                {!state
                  ? "Checking..."
                  : !state.bluetoothAvailable
                    ? "Unavailable"
                    : state.bluetoothEnabled
                      ? "Active"
                      : "Off"}
              </div>
            </div>
          </div>
          <span
            className="h-2 w-2 rounded-full"
            style={{
              backgroundColor: state?.bluetoothEnabled
                ? "var(--island-accent-indigo)"
                : "var(--island-track)",
            }}
          />
        </button>

        {/* Windows Dark / Light Mode */}
        <button
          type="button"
          disabled={!state || busy !== null}
          onClick={() => state && toggleTheme(!state.windowsDarkMode)}
          className="island-focus-ring flex h-[60px] cursor-pointer items-center justify-between rounded-[14px] px-3 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98] disabled:opacity-45"
          style={{
            backgroundColor: state?.windowsDarkMode
              ? "color-mix(in srgb, var(--island-accent-violet) 12%, transparent)"
              : "var(--island-badge-warn-bg)",
            border: state?.windowsDarkMode
              ? "1px solid color-mix(in srgb, var(--island-accent-violet) 36%, transparent)"
              : "1px solid var(--island-badge-warn-border)",
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.windowsDarkMode
                  ? "color-mix(in srgb, var(--island-accent-violet) 18%, transparent)"
                  : "var(--island-badge-warn-bg)",
                color: state?.windowsDarkMode
                  ? "var(--island-accent-violet)"
                  : "var(--island-accent-amber)",
              }}
            >
              {state?.windowsDarkMode ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}
            </span>
            <div>
              <div className="text-[13px] font-semibold text-[var(--island-text-primary)]">
                Windows Theme
              </div>
              <div className="text-[11px] text-[var(--island-text-secondary)]">
                {!state ? "Checking..." : state.windowsDarkMode ? "Dark Mode" : "Light Mode"}
              </div>
            </div>
          </div>
          <span
            className="rounded-md px-2 py-0.5 text-[10.5px] font-semibold text-[var(--island-text-secondary)]"
            style={{ backgroundColor: "var(--island-surface-active)" }}
          >
            Switch
          </span>
        </button>

        {/* VPN Tunnel Status + Windows VPN Settings */}
        <button
          type="button"
          onClick={() => void openVpnSettings().catch((e) => onNotice(String(e)))}
          className="island-focus-ring flex h-[60px] cursor-pointer items-center justify-between rounded-[14px] px-3 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98]"
          style={{
            backgroundColor: state?.vpnName
              ? "var(--island-badge-ok-bg)"
              : "var(--island-surface)",
            border: state?.vpnName
              ? "1px solid var(--island-badge-ok-border)"
              : "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex min-w-0 items-center gap-3">
            <span
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.vpnName
                  ? "var(--island-badge-ok-bg)"
                  : "var(--island-surface-active)",
                color: state?.vpnName ? "var(--island-ok)" : "var(--island-text-secondary)",
              }}
            >
              {state?.vpnName ? (
                <ShieldCheck className="h-4 w-4" />
              ) : (
                <Shield className="h-4 w-4" />
              )}
            </span>
            <div className="min-w-0">
              <div className="text-[13px] font-semibold text-[var(--island-text-primary)]">
                VPN
              </div>
              <div className="truncate text-[11px] text-[var(--island-text-secondary)]">
                {state?.vpnName ? state.vpnName : "Disconnected · Open settings"}
              </div>
            </div>
          </div>
          <ExternalLink className="h-3.5 w-3.5 shrink-0 text-[var(--island-text-muted)]" />
        </button>
      </div>

      {/* Keep Awake (Caffeine Mode) Bar */}
      <div
        className="flex items-center justify-between gap-2.5 rounded-[14px] px-3 py-2"
        style={{
          backgroundColor: keepAwake.active
            ? "var(--island-badge-warn-bg)"
            : "var(--island-surface)",
          border: keepAwake.active
            ? "1px solid var(--island-badge-warn-border)"
            : "1px solid var(--island-hairline)",
        }}
      >
        <button
          type="button"
          onClick={() => onSetKeepAwake(!keepAwake.active, keepAwake.active ? null : keepAwake.durationMins)}
          className="island-focus-ring flex min-w-0 cursor-pointer items-center gap-2.5 text-left"
        >
          <span
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[9px]"
            style={{
              backgroundColor: keepAwake.active
                ? "var(--island-badge-warn-bg)"
                : "var(--island-surface-active)",
              color: keepAwake.active ? "var(--island-warn)" : "var(--island-text-secondary)",
            }}
          >
            <Coffee className="h-3.5 w-3.5" strokeWidth={2} />
          </span>
          <div className="min-w-0">
            <div className="text-[12px] font-semibold text-[var(--island-text-primary)]">
              Keep Awake
            </div>
            <div className="font-mono-tabular text-[10.5px] text-[var(--island-text-secondary)]">
              {formatAwakeRemaining(keepAwake)}
            </div>
          </div>
        </button>

        <div className="flex shrink-0 items-center gap-1">
          {AWAKE_PRESETS.map(({ mins, label }) => {
            const selected =
              keepAwake.active && !keepAwake.autoApp && keepAwake.durationMins === mins;
            return (
              <button
                key={label}
                type="button"
                onClick={() =>
                  selected ? onSetKeepAwake(false, null) : onSetKeepAwake(true, mins)
                }
                className="island-focus-ring font-mono-tabular cursor-pointer rounded-md px-2 py-1 text-[10.5px] font-semibold transition-colors"
                style={{
                  backgroundColor: selected
                    ? "var(--island-warn)"
                    : "var(--island-surface-active)",
                  color: selected ? "#0b0d12" : "var(--island-text-secondary)",
                }}
                title={
                  mins === null
                    ? "Keep display & PC awake indefinitely"
                    : `Keep awake for ${label}`
                }
              >
                {label}
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => onToggleAutoKeepAwake(!autoKeepAwakeApps)}
            className="island-focus-ring cursor-pointer rounded-md px-2 py-1 text-[10px] font-semibold transition-colors"
            style={{
              backgroundColor: autoKeepAwakeApps
                ? "var(--island-badge-ok-bg)"
                : "var(--island-surface-active)",
              border: autoKeepAwakeApps
                ? "1px solid var(--island-badge-ok-border)"
                : "1px solid transparent",
              color: autoKeepAwakeApps ? "var(--island-ok)" : "var(--island-text-secondary)",
            }}
            title="Auto Keep Awake while PowerPoint, Zoom, Teams, OBS, VLC, or mpv is active"
          >
            Auto
          </button>
        </div>
      </div>

      {/* Hardware Display Brightness Bar (DDC/CI + WMI fallback) */}
      <div
        className="flex items-center gap-3 rounded-[14px] px-3 py-2.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <SunMedium
          className="h-4 w-4 shrink-0"
          style={{ color: "var(--island-accent-amber)" }}
          strokeWidth={1.9}
        />
        <span className="shrink-0 text-[12px] font-semibold text-[var(--island-text-primary)]">
          Brightness
        </span>
        <div className="flex-1">
          <FluidSlider
            value={brightnessDraft}
            min={5}
            max={100}
            step={1}
            wheelStep={5}
            ariaLabel="Display Brightness"
            accentColor="var(--island-accent-amber)"
            onChange={(val) => setBrightnessDraft(val)}
            onCommit={(val) => {
              void setDisplayBrightness(val)
                .then((applied) => setBrightnessDraft(applied))
                .catch((e) => onNotice(String(e)));
            }}
          />
        </div>
        <span className="font-mono-tabular w-9 text-right text-[11.5px] font-semibold text-[var(--island-text-secondary)]">
          {state && !state.brightnessAvailable ? "N/A" : `${Math.round(brightnessDraft)}%`}
        </span>
      </div>

      {/* Connected Bluetooth Device Batteries (native Windows PnP DEVPKEY_Bluetooth_Battery) */}
      {state && state.bluetoothDevices.length > 0 && (
        <div
          className="no-scrollbar flex items-center gap-2 overflow-x-auto rounded-[13px] px-3 py-2"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          <span className="shrink-0 text-[10.5px] font-bold tracking-[0.06em] text-[var(--island-text-muted)] uppercase">
            BT Battery
          </span>
          {state.bluetoothDevices.map((dev) => {
            const low = dev.batteryPercent <= 20;
            return (
              <span
                key={dev.name}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                style={{
                  backgroundColor: low
                    ? "var(--island-badge-danger-bg)"
                    : "var(--island-badge-ok-bg)",
                  border: low
                    ? "1px solid var(--island-badge-danger-border)"
                    : "1px solid var(--island-badge-ok-border)",
                  color: low ? "var(--island-badge-danger-fg)" : "var(--island-badge-ok-fg)",
                }}
              >
                <Bluetooth className="h-3 w-3 shrink-0" strokeWidth={2.1} />
                <span className="max-w-[130px] truncate">{dev.name}</span>
                <span className="font-mono-tabular inline-flex items-center gap-0.5">
                  <BatteryMedium className="h-3 w-3" strokeWidth={2} />
                  {dev.batteryPercent}%
                </span>
              </span>
            );
          })}
        </div>
      )}
    </div>
  );
}
