import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Activity, MediaSnapshot, StatusHudEvent, SystemTelemetry } from "../types";
import { CompactPill } from "./CompactPill";

const BASE_MEDIA: MediaSnapshot = {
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

const BASE_TELEMETRY: SystemTelemetry = {
  cpuPercent: 14,
  ramUsedGb: 8.2,
  ramTotalGb: 16,
  ramPercent: 51,
  batteryPercent: 86,
  isCharging: false,
  netDownBps: 2_048_000,
  netUpBps: 128_000,
  timeShort: "09:41",
  timeFull: "09:41:00",
  dateLabel: "Thu, Jan 1",
};

function renderPill(overrides: {
  activity?: Activity;
  media?: MediaSnapshot;
  statusHud?: StatusHudEvent | null;
  volumeHud?: { volumePercent: number; muted: boolean } | null;
  keepAwakeActive?: boolean;
}) {
  return renderToStaticMarkup(
    <CompactPill
      activity={overrides.activity ?? { kind: "idle" }}
      media={overrides.media ?? BASE_MEDIA}
      telemetry={BASE_TELEMETRY}
      weather={null}
      volumeHud={overrides.volumeHud ?? null}
      statusHud={overrides.statusHud ?? null}
      audioPeakRef={{ current: 0 }}
      micMuted={false}
      keepAwakeActive={overrides.keepAwakeActive ?? false}
      useFahrenheit={false}
      character="none"
      accentHex="#e85d75"
      hovered={false}
      activeLyric={null}
      shelfCount={0}
      showNetworkSpeed={true}
      oledDimmed={false}
      pixelShift={{ x: 0, y: 0 }}
      onStopRecording={() => {}}
      onOpenMeetingUrl={() => {}}
    />
  );
}

describe("CompactPill rendering regression suite", () => {
  it("renders Focus timer countdown and recording HUD without NaN or undefined", () => {
    const timerHtml = renderPill({
      activity: { kind: "timerRunning", remainingSecs: 1495, totalSecs: 1500 },
    });
    expect(timerHtml).toContain("24:55");
    expect(timerHtml).toContain("Focus · 09:41");
    expect(timerHtml).not.toContain("NaN");
    expect(timerHtml).not.toContain("undefined");

    const recHtml = renderPill({
      activity: { kind: "screenRecording", elapsedSecs: 75, format: "MP4" },
    });
    expect(recHtml).toContain("01:15");
    expect(recHtml).toContain("MP4");
    expect(recHtml).not.toContain("NaN");
  });

  it("renders download, agent, privacy, and calendar meeting activities accurately", () => {
    const dlHtml = renderPill({
      activity: {
        kind: "download",
        fileName: "rustup-init.exe",
        sizeLabel: "14 MB",
        speedMbps: 12.4,
        progress: 0.6,
      },
    });
    expect(dlHtml).toContain("rustup-init.exe");
    expect(dlHtml).toContain("12.4 MB/s");

    const agentHtml = renderPill({
      activity: {
        kind: "agentAttention",
        agentName: "Claude Code",
        summary: "Waiting approval",
        waitingApproval: true,
      },
    });
    expect(agentHtml).toContain("Claude Code");
    expect(agentHtml).toContain("Waiting approval");

    const privacyHtml = renderPill({
      activity: { kind: "privacy", source: "microphone", appName: "Discord" },
    });
    expect(privacyHtml).toContain("Discord");
    expect(privacyHtml).toContain("Mic live");

    const meetingHtml = renderPill({
      activity: {
        kind: "meeting",
        title: "Daily Standup",
        startsInMins: 4,
        inProgress: false,
        joinUrl: "https://meet.google.com/abc-defg-hij",
      },
    });
    expect(meetingHtml).toContain("Daily Standup");
    expect(meetingHtml).toContain("in 4m");
    expect(meetingHtml).toContain("Join");
  });

  it("renders power, USB, audio, awake, and volume micro-HUDs cleanly", () => {
    const powerHtml = renderPill({
      statusHud: { kind: "power", label: "On Battery", detail: "86% · 3h 20m", active: false },
    });
    expect(powerHtml).toContain("On Battery");
    expect(powerHtml).toContain("86% · 3h 20m");

    const usbHtml = renderPill({
      statusHud: { kind: "usb", label: "USB Connected", detail: "E: · SanDisk", active: true },
    });
    expect(usbHtml).toContain("USB Connected");
    expect(usbHtml).toContain("E: · SanDisk");

    const audioHtml = renderPill({
      statusHud: { kind: "audio", label: "Audio Output", detail: "Headphones", active: true },
    });
    expect(audioHtml).toContain("Audio Output");
    expect(audioHtml).toContain("Headphones");

    const volHtml = renderPill({
      volumeHud: { volumePercent: 64, muted: false },
    });
    expect(volHtml).toContain("64%");
    expect(volHtml).not.toContain("NaN");
  });

  it("renders idle pill with Keep Awake indicator and battery/network badges", () => {
    const idleHtml = renderPill({ keepAwakeActive: true });
    expect(idleHtml).toContain("09:41");
    expect(idleHtml).toContain("86%");
    expect(idleHtml).toContain("Keep Awake active");
    expect(idleHtml).not.toContain("NaN");
  });
});
