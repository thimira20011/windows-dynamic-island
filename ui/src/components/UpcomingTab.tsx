import type { TabId } from "../types";

const PHASE_COPY: Record<
  Exclude<TabId, "home" | "clipboard" | "textTools" | "settings">,
  { title: string; phase: string; summary: string; chips: readonly string[] }
> = {
  shelf: {
    title: "Drag-and-Drop File Shelf",
    phase: "Next Milestone",
    summary:
      "Drop files onto the top notch to hold temporary bundles and drag them back out into browsers, Slack, or Explorer.",
    chips: ["Auto-expand on drag", "Native OLE drag-out", "Live pill file count"],
  },
  note: {
    title: "Notes, Pomodoro Timer & Reminders",
    phase: "Phase 5",
    summary:
      "Foldered rich-text checklists paired with a circular countdown ring and offline natural-language reminders.",
    chips: ["Folders & checklists", "Circular Pomodoro ring", "Natural-language dates"],
  },
  aiChat: {
    title: "Local BYOK AI Chat",
    phase: "Phase 7",
    summary:
      "Streaming OpenAI-compatible chat (OpenAI, OpenRouter, Groq, Ollama) with Windows DPAPI key encryption and SQLite history.",
    chips: ["OpenAI & Ollama", "DPAPI encrypted key", "1-click clipboard context"],
  },
  weather: {
    title: "Weather Forecast",
    phase: "Phase 7",
    summary:
      "Keyless Open-Meteo current conditions inside the pill plus hourly and 7-day forecasts cached locally in SQLite.",
    chips: ["Keyless Open-Meteo", "30-min SQLite cache", "Compact pill badge"],
  },
  toggles: {
    title: "Quick Toggles",
    phase: "Phase 7",
    summary:
      "Direct native Windows hardware controls with zero external background agents.",
    chips: ["Wi-Fi & Bluetooth", "VPN switch", "Windows Dark Mode", "Brightness"],
  },
};

export function UpcomingTab({
  tab,
}: {
  tab: Exclude<TabId, "home" | "clipboard" | "textTools" | "settings">;
}) {
  const info = PHASE_COPY[tab];
  return (
    <div
      className="tab-enter flex h-[264px] flex-col items-center justify-center rounded-[17px] px-8 text-center"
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
        Queued · {info.phase}
      </span>
      <h2 className="mt-2.5 text-[16px] font-bold tracking-[-0.02em] text-[var(--island-text-primary)]">
        {info.title}
      </h2>
      <p className="mt-1.5 max-w-[430px] text-[12px] leading-relaxed text-[var(--island-text-secondary)]">
        {info.summary}
      </p>
      <div className="mt-4 flex flex-wrap justify-center gap-1.5">
        {info.chips.map((chip) => (
          <span
            key={chip}
            className="rounded-full px-2.5 py-1 text-[11px] font-medium text-[var(--island-text-secondary)]"
            style={{
              backgroundColor: "rgba(255, 255, 255, 0.04)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            {chip}
          </span>
        ))}
      </div>
    </div>
  );
}
