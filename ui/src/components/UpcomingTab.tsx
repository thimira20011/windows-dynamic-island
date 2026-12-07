import type { TabId } from "../types";

const PHASE_COPY: Record<
  Exclude<TabId, "home" | "settings">,
  { title: string; phase: string; summary: string }
> = {
  clipboard: {
    title: "Clipboard History",
    phase: "Phase 4",
    summary:
      "Local SQLite history with instant no-focus-steal paste directly into your active window and password-manager exclusion.",
  },
  shelf: {
    title: "Drag-and-Drop File Shelf",
    phase: "Phase 4",
    summary:
      "Drop files onto the top notch to hold temporary bundles and drag them back out into browsers, Slack, or Explorer.",
  },
  textTools: {
    title: "Text Tools",
    phase: "Phase 4",
    summary:
      "Zero-latency offline case transforms, plain-text strip, JSON prettifier, URL/Base64 codec, regex & hashes.",
  },
  aiChat: {
    title: "Local BYOK AI Chat",
    phase: "Phase 7",
    summary:
      "Streaming OpenAI-compatible chat (OpenAI, OpenRouter, Groq, Ollama) with DPAPI-encrypted keys and local SQLite threads.",
  },
  note: {
    title: "Notes, Timer & Reminders",
    phase: "Phase 5",
    summary:
      "Foldered rich-text checklists alongside a circular Pomodoro timer and deterministic natural-language reminders.",
  },
  weather: {
    title: "Weather Forecast",
    phase: "Phase 7",
    summary:
      "Keyless Open-Meteo current conditions in the pill plus hourly and 7-day forecasts cached locally.",
  },
  toggles: {
    title: "Quick Toggles",
    phase: "Phase 7",
    summary:
      "Native Windows controls for Wi-Fi, Bluetooth, VPN, System Dark/Light mode, and display brightness.",
  },
};

export function UpcomingTab({ tab }: { tab: Exclude<TabId, "home" | "settings"> }) {
  const info = PHASE_COPY[tab];
  return (
    <div
      className="flex h-[250px] flex-col items-center justify-center rounded-[16px] px-8 text-center"
      style={{
        backgroundColor: "var(--island-surface)",
        border: "1px solid var(--island-hairline)",
      }}
    >
      <span
        className="font-mono-tabular rounded-full px-2.5 py-0.5 text-[10.5px] font-semibold uppercase"
        style={{
          backgroundColor: "var(--island-surface-active)",
          color: "var(--island-accent-dynamic)",
        }}
      >
        Scheduled · {info.phase}
      </span>
      <h2 className="mt-2.5 text-[16px] font-bold tracking-[-0.02em] text-[var(--island-text-primary)]">
        {info.title}
      </h2>
      <p className="mt-1.5 max-w-[440px] text-[12.5px] leading-relaxed text-[var(--island-text-secondary)]">
        {info.summary}
      </p>
    </div>
  );
}
