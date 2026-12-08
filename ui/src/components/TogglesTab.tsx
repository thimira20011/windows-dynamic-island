import {
  Bluetooth,
  BluetoothOff,
  ExternalLink,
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
import type { QuickTogglesState } from "../types";
import { FluidSlider } from "./FluidSlider";

interface TogglesTabProps {
  onNotice: (msg: string) => void;
}

export function TogglesTab({ onNotice }: TogglesTabProps) {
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
    <div className="tab-enter flex h-full flex-col gap-2.5">
      {/* Header row */}
      <div className="flex items-center justify-between px-0.5">
        <span className="text-[11px] font-semibold tracking-[0.06em] text-[var(--island-text-muted)] uppercase">
          System Quick Toggles
        </span>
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

      {/* 2x2 Primary Hardware Toggles Grid */}
      <div className="grid grid-cols-2 gap-2.5">
        {/* Wi-Fi */}
        <button
          type="button"
          disabled={!state?.wifiAvailable || busy !== null}
          onClick={() => state && toggleRadio("wifi", !state.wifiEnabled)}
          className="flex h-[74px] cursor-pointer items-center justify-between rounded-[16px] px-3.5 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98] disabled:cursor-default disabled:opacity-45"
          style={{
            backgroundColor: state?.wifiEnabled
              ? "rgba(56, 189, 248, 0.13)"
              : "var(--island-surface)",
            border: state?.wifiEnabled
              ? "1px solid rgba(56, 189, 248, 0.4)"
              : "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.wifiEnabled
                  ? "rgba(56, 189, 248, 0.22)"
                  : "rgba(255,255,255,0.05)",
                color: state?.wifiEnabled ? "#38bdf8" : "var(--island-text-secondary)",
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
              backgroundColor: state?.wifiEnabled ? "#38bdf8" : "rgba(255,255,255,0.18)",
            }}
          />
        </button>

        {/* Bluetooth */}
        <button
          type="button"
          disabled={!state?.bluetoothAvailable || busy !== null}
          onClick={() => state && toggleRadio("bluetooth", !state.bluetoothEnabled)}
          className="flex h-[74px] cursor-pointer items-center justify-between rounded-[16px] px-3.5 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98] disabled:cursor-default disabled:opacity-45"
          style={{
            backgroundColor: state?.bluetoothEnabled
              ? "rgba(129, 140, 248, 0.14)"
              : "var(--island-surface)",
            border: state?.bluetoothEnabled
              ? "1px solid rgba(129, 140, 248, 0.42)"
              : "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.bluetoothEnabled
                  ? "rgba(129, 140, 248, 0.22)"
                  : "rgba(255,255,255,0.05)",
                color: state?.bluetoothEnabled ? "#818cf8" : "var(--island-text-secondary)",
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
              backgroundColor: state?.bluetoothEnabled ? "#818cf8" : "rgba(255,255,255,0.18)",
            }}
          />
        </button>

        {/* Windows Dark / Light Mode */}
        <button
          type="button"
          disabled={!state || busy !== null}
          onClick={() => state && toggleTheme(!state.windowsDarkMode)}
          className="flex h-[74px] cursor-pointer items-center justify-between rounded-[16px] px-3.5 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98] disabled:opacity-45"
          style={{
            backgroundColor: state?.windowsDarkMode
              ? "rgba(167, 139, 250, 0.12)"
              : "rgba(251, 191, 36, 0.12)",
            border: state?.windowsDarkMode
              ? "1px solid rgba(167, 139, 250, 0.36)"
              : "1px solid rgba(251, 191, 36, 0.36)",
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.windowsDarkMode
                  ? "rgba(167, 139, 250, 0.2)"
                  : "rgba(251, 191, 36, 0.2)",
                color: state?.windowsDarkMode ? "#c4b5fd" : "#fbbf24",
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
          <span className="rounded-md bg-white/8 px-2 py-0.5 text-[10px] font-semibold text-[var(--island-text-secondary)]">
            Switch
          </span>
        </button>

        {/* VPN Tunnel Status + Windows VPN Settings */}
        <button
          type="button"
          onClick={() => void openVpnSettings().catch((e) => onNotice(String(e)))}
          className="flex h-[74px] cursor-pointer items-center justify-between rounded-[16px] px-3.5 text-left transition-all hover:bg-[var(--island-surface-hover)] active:scale-[0.98]"
          style={{
            backgroundColor: state?.vpnName
              ? "rgba(52, 211, 153, 0.13)"
              : "var(--island-surface)",
            border: state?.vpnName
              ? "1px solid rgba(52, 211, 153, 0.4)"
              : "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex min-w-0 items-center gap-3">
            <span
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px]"
              style={{
                backgroundColor: state?.vpnName
                  ? "rgba(52, 211, 153, 0.22)"
                  : "rgba(255,255,255,0.05)",
                color: state?.vpnName ? "#34d399" : "var(--island-text-secondary)",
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

      {/* Hardware Display Brightness Bar (DDC/CI + WMI fallback) */}
      <div
        className="flex items-center gap-3 rounded-[15px] px-3.5 py-3"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <SunMedium className="h-4 w-4 shrink-0 text-amber-400" strokeWidth={1.9} />
        <span className="shrink-0 text-[12px] font-semibold text-[var(--island-text-primary)]">
          Brightness
        </span>
        <div className="flex-1">
          <FluidSlider
            value={brightnessDraft}
            min={5}
            max={100}
            step={1}
            ariaLabel="Display Brightness"
            accentColor="#fbbf24"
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
    </div>
  );
}
