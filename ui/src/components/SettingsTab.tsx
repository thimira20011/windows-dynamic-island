import { Cat, Monitor, Moon, Power, Sparkles, Sun, Waves } from "lucide-react";
import type { IslandSettings, MonitorDescriptor } from "../types";

interface SettingsTabProps {
  settings: IslandSettings;
  monitors: MonitorDescriptor[];
  onChange: (next: IslandSettings) => void;
  onQuit: () => void;
}

export function SettingsTab({
  settings,
  monitors,
  onChange,
  onQuit,
}: SettingsTabProps) {
  const patch = (partial: Partial<IslandSettings>) => {
    onChange({ ...settings, ...partial });
  };

  return (
    <div className="grid grid-cols-2 gap-2.5">
      {/* Left column: Appearance & Personalization */}
      <div
        className="flex flex-col gap-3 rounded-[16px] p-3.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="text-[11px] font-bold tracking-[0.06em] text-[var(--island-text-secondary)] uppercase">
          Appearance
        </div>

        {/* Theme Switch */}
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12.5px] font-medium">Theme</span>
          <div className="flex rounded-full bg-[var(--island-shell)] p-0.5">
            <button
              type="button"
              onClick={() => patch({ theme: "dark" })}
              className="flex cursor-pointer items-center gap-1.5 rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition-colors"
              style={{
                backgroundColor:
                  settings.theme === "dark" ? "var(--island-surface-active)" : "transparent",
                color:
                  settings.theme === "dark"
                    ? "var(--island-text-primary)"
                    : "var(--island-text-secondary)",
              }}
            >
              <Moon className="h-3.5 w-3.5" strokeWidth={1.75} />
              Obsidian
            </button>
            <button
              type="button"
              onClick={() => patch({ theme: "light" })}
              className="flex cursor-pointer items-center gap-1.5 rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition-colors"
              style={{
                backgroundColor:
                  settings.theme === "light" ? "var(--island-surface-active)" : "transparent",
                color:
                  settings.theme === "light"
                    ? "var(--island-text-primary)"
                    : "var(--island-text-secondary)",
              }}
            >
              <Sun className="h-3.5 w-3.5" strokeWidth={1.75} />
              Daylight
            </button>
          </div>
        </div>

        {/* Scale slider */}
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between text-[12.5px]">
            <span className="font-medium">Island Scale</span>
            <span className="font-mono-tabular text-[11.5px] text-[var(--island-text-secondary)]">
              {Math.round(settings.scale * 100)}%
            </span>
          </div>
          <input
            type="range"
            min={0.85}
            max={1.15}
            step={0.05}
            value={settings.scale}
            onChange={(e) => patch({ scale: Number(e.target.value) })}
            className="h-1.5 w-full cursor-pointer accent-[var(--island-accent-dynamic)]"
          />
        </div>

        {/* Pill Character */}
        <div className="flex items-center justify-between gap-2">
          <span className="inline-flex items-center gap-1.5 text-[12.5px] font-medium">
            <Cat className="h-3.5 w-3.5 text-[var(--island-text-secondary)]" strokeWidth={1.75} />
            Pill Character
          </span>
          <div className="flex rounded-full bg-[var(--island-shell)] p-0.5">
            {(["none", "cat"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => patch({ character: mode })}
                className="cursor-pointer rounded-full px-2.5 py-1 text-[11.5px] font-semibold capitalize transition-colors"
                style={{
                  backgroundColor:
                    settings.character === mode ? "var(--island-surface-active)" : "transparent",
                  color:
                    settings.character === mode
                      ? "var(--island-text-primary)"
                      : "var(--island-text-secondary)",
                }}
              >
                {mode === "none" ? "Off" : "Cat"}
              </button>
            ))}
          </div>
        </div>

        {/* Liquid Wave toggle */}
        <ToggleRow
          icon={<Waves className="h-3.5 w-3.5" strokeWidth={1.75} />}
          label="Audio Liquid Wave"
          checked={settings.liquidWaveEnabled}
          onToggle={(v) => patch({ liquidWaveEnabled: v })}
        />
      </div>

      {/* Right column: Behavior, Display & Power */}
      <div
        className="flex flex-col justify-between gap-3 rounded-[16px] p-3.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="flex flex-col gap-3">
          <div className="text-[11px] font-bold tracking-[0.06em] text-[var(--island-text-secondary)] uppercase">
            Display & System
          </div>

          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="monitor-select"
              className="inline-flex items-center gap-1.5 text-[12.5px] font-medium"
            >
              <Monitor className="h-3.5 w-3.5 text-[var(--island-text-secondary)]" strokeWidth={1.75} />
              Display
            </label>
            <select
              id="monitor-select"
              value={settings.preferredMonitor ?? ""}
              onChange={(e) =>
                patch({ preferredMonitor: e.target.value === "" ? null : e.target.value })
              }
              className="h-8 cursor-pointer rounded-[10px] px-2.5 text-[12px] outline-none"
              style={{
                backgroundColor: "var(--island-shell)",
                color: "var(--island-text-primary)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <option value="">Primary Monitor (Auto)</option>
              {monitors.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name} · {m.width}×{m.height}
                </option>
              ))}
            </select>
          </div>

          <ToggleRow
            icon={<Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Auto-hide in Fullscreen"
            checked={settings.autoHideFullscreen}
            onToggle={(v) => patch({ autoHideFullscreen: v })}
          />

          <ToggleRow
            icon={<Power className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Launch at Windows Sign-In"
            checked={settings.launchAtLogin}
            onToggle={(v) => patch({ launchAtLogin: v })}
          />
        </div>

        <button
          type="button"
          onClick={onQuit}
          className="flex h-8 w-full cursor-pointer items-center justify-center gap-1.5 rounded-[10px] text-[12px] font-semibold transition-opacity hover:opacity-90"
          style={{
            backgroundColor: "color-mix(in srgb, var(--island-danger) 16%, transparent)",
            color: "var(--island-danger)",
            border: "1px solid color-mix(in srgb, var(--island-danger) 30%, transparent)",
          }}
        >
          <Power className="h-3.5 w-3.5" strokeWidth={1.85} />
          Quit Windows Dynamic Island
        </button>
      </div>
    </div>
  );
}

function ToggleRow({
  icon,
  label,
  checked,
  onToggle,
}: {
  icon: React.ReactNode;
  label: string;
  checked: boolean;
  onToggle: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onToggle(!checked)}
      className="flex w-full cursor-pointer items-center justify-between gap-2 text-left"
    >
      <span className="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--island-text-primary)]">
        <span className="text-[var(--island-text-secondary)]">{icon}</span>
        {label}
      </span>
      <span
        className="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors duration-150"
        style={{
          backgroundColor: checked ? "var(--island-ok)" : "var(--island-surface-active)",
        }}
      >
        <span
          className="h-3.5 w-3.5 rounded-full bg-white shadow transition-transform duration-150"
          style={{ transform: checked ? "translateX(19px)" : "translateX(3px)" }}
        />
      </span>
    </button>
  );
}
