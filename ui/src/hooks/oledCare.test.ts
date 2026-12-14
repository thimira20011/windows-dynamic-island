import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { CompactPill } from "../components/CompactPill";
import type { Activity, MediaSnapshot, SystemTelemetry } from "../types";
import { resolveOledCareFlags } from "./useOledCare";

const IDLE_ACTIVITY: Activity = { kind: "idle" };

const IDLE_MEDIA: MediaSnapshot = {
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
  accentHex: "#f472b6",
};

const TELEMETRY: SystemTelemetry = {
  cpuPercent: 12,
  ramUsedGb: 8.2,
  ramTotalGb: 16,
  ramPercent: 51,
  batteryPercent: 85,
  isCharging: false,
  netDownBps: 0,
  netUpBps: 0,
  timeShort: "10:30",
  timeFull: "10:30:00",
  dateLabel: "Thu, Dec 10",
};

describe("OLED Idle Dim & Stealth Care", () => {
  it("activates isOledDimmed in dim mode and isStealthCollapsed in stealthCollapse mode only while collapsed & idle", () => {
    const dimCfg = {
      enabled: true,
      pixelShift: true,
      idleBehavior: "dim" as const,
      idleTimeoutSecs: 15,
    };
    expect(resolveOledCareFlags(dimCfg, false, true)).toEqual({
      isStealthCollapsed: false,
      isOledDimmed: true,
    });
    expect(resolveOledCareFlags(dimCfg, true, true)).toEqual({
      isStealthCollapsed: false,
      isOledDimmed: false,
    });
    expect(
      resolveOledCareFlags({ ...dimCfg, idleBehavior: "stealthCollapse" }, false, true)
    ).toEqual({
      isStealthCollapsed: true,
      isOledDimmed: false,
    });
    expect(resolveOledCareFlags({ ...dimCfg, enabled: false }, false, true)).toEqual({
      isStealthCollapsed: false,
      isOledDimmed: false,
    });
  });

  it("renders OLED dim opacity and pixelShift on an outer wrapper separate from .pill-swap-enter", () => {
    const dimmedHtml = renderToStaticMarkup(
      createElement(CompactPill, {
        activity: IDLE_ACTIVITY,
        media: IDLE_MEDIA,
        telemetry: TELEMETRY,
        weather: null,
        volumeHud: null,
        audioPeakRef: { current: 0 },
        micMuted: false,
        useFahrenheit: false,
        character: "none",
        accentHex: "#f472b6",
        hovered: false,
        activeLyric: null,
        shelfCount: 0,
        showNetworkSpeed: false,
        oledDimmed: true,
        paused: true,
        pixelShift: { x: 2, y: 1 },
        onStopRecording: () => {},
      })
    );

    // Outer wrapper carries data-oled-dimmed + opacity:0.34 + pixel-shift transform, NOT .pill-swap-enter.
    expect(dimmedHtml).toMatch(
      /^<div class="h-full w-full" style="transform:translate3d\(2px, 1px, 0\);opacity:0\.34;transition:[^"]+" data-oled-dimmed="true"><div class="pill-swap-enter /
    );

    const activeHtml = renderToStaticMarkup(
      createElement(CompactPill, {
        activity: IDLE_ACTIVITY,
        media: IDLE_MEDIA,
        telemetry: TELEMETRY,
        weather: null,
        volumeHud: null,
        audioPeakRef: { current: 0 },
        micMuted: false,
        useFahrenheit: false,
        character: "none",
        accentHex: "#f472b6",
        hovered: false,
        activeLyric: null,
        shelfCount: 0,
        showNetworkSpeed: false,
        oledDimmed: false,
        paused: false,
        pixelShift: { x: 0, y: 0 },
        onStopRecording: () => {},
      })
    );

    expect(activeHtml).toContain('opacity:1;');
    expect(activeHtml).toContain('data-oled-dimmed="false"');
  });

  it("renders transient Status HUD badges for Caps Lock and Bluetooth battery connect", () => {
    const btHtml = renderToStaticMarkup(
      createElement(CompactPill, {
        activity: IDLE_ACTIVITY,
        media: IDLE_MEDIA,
        telemetry: TELEMETRY,
        weather: null,
        volumeHud: null,
        statusHud: { kind: "bluetooth", label: "WH-1000XM5", detail: "86%", active: true },
        audioPeakRef: { current: 0 },
        micMuted: false,
        useFahrenheit: false,
        character: "none",
        accentHex: "#38bdf8",
        hovered: false,
        activeLyric: null,
        shelfCount: 0,
        showNetworkSpeed: false,
        oledDimmed: false,
        paused: false,
        pixelShift: { x: 0, y: 0 },
        onStopRecording: () => {},
      })
    );
    expect(btHtml).toContain("WH-1000XM5");
    expect(btHtml).toContain("86%");

    const capsHtml = renderToStaticMarkup(
      createElement(CompactPill, {
        activity: IDLE_ACTIVITY,
        media: IDLE_MEDIA,
        telemetry: TELEMETRY,
        weather: null,
        volumeHud: null,
        statusHud: { kind: "capsLock", label: "Caps Lock", detail: "ON", active: true },
        audioPeakRef: { current: 0 },
        micMuted: false,
        useFahrenheit: false,
        character: "none",
        accentHex: "#fbbf24",
        hovered: false,
        activeLyric: null,
        shelfCount: 0,
        showNetworkSpeed: false,
        oledDimmed: false,
        paused: false,
        pixelShift: { x: 0, y: 0 },
        onStopRecording: () => {},
      })
    );
    expect(capsHtml).toContain("Caps Lock");
    expect(capsHtml).toContain("ON");
  });
});
