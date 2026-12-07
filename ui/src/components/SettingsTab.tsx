import {
  Cat,
  Monitor,
  Music,
  Power,
  ShieldAlert,
  Sparkles,
  Waves,
} from "lucide-react";
import type {
  IslandSettings,
  MonitorDescriptor,
  OledIdleBehavior,
  SurfaceMaterial,
} from "../types";

interface SettingsTabProps {
  settings: IslandSettings;
  monitors: MonitorDescriptor[];
  onChange: (next: IslandSettings) => void;
  onQuit: () => void;
}

const SURFACES: ReadonlyArray<{ id: SurfaceMaterial; label: string }> = [
  { id: "oledBlack", label: "OLED Black" },
  { id: "liquidGlassDark", label: "Liquid Glass" },
  { id: "frostedLight", label: "Frosted Light" },
];

const IDLE_MODES: ReadonlyArray<{ id: OledIdleBehavior; label: string }> = [
  { id: "off", label: "Off" },
  { id: "dim", label: "Dim" },
  { id: "stealthCollapse", label: "Stealth" },
];

export function SettingsTab({
  settings,
  monitors,
  onChange,
  onQuit,
}: SettingsTabProps) {
  const patch = (partial: Partial<IslandSettings>) => {
    onChange({ ...settings, ...partial });
  };

  const patchOled = (partial: Partial<IslandSettings["oledCare"]>) => {
    onChange({
      ...settings,
      oledCare: { ...settings.oledCare, ...partial },
    });
  };

  return (
    <div className="grid h-[256px] grid-cols-2 gap-2.5">
      {/* Left column: Surface Material & Hardware OLED Burn-In Care */}
      <div
        className="island-scroll flex flex-col gap-2.5 overflow-y-auto rounded-[16px] p-3"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="text-[10.5px] font-bold tracking-[0.06em] text-[var(--island-text-secondary)] uppercase">
          Surface & OLED Care
        </div>

        {/* Surface Material Picker */}
        <div className="grid grid-cols-3 gap-1 rounded-[10px] bg-black/25 p-0.5">
          {SURFACES.map(({ id, label }) => {
            const active = settings.surface === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() =>
                  patch({
                    surface: id,
                    theme: id === "frostedLight" ? "light" : "dark",
                  })
                }
                className="cursor-pointer rounded-[8px] py-1.5 text-[11px] font-semibold transition-colors"
                style={{
                  backgroundColor: active
                    ? "var(--island-surface-active)"
                    : "transparent",
                  color: active
                    ? "var(--island-text-primary)"
                    : "var(--island-text-secondary)",
                }}
              >
                {label}
              </button>
            );
          })}
        </div>

        <ToggleRow
          icon={<ShieldAlert className="h-3.5 w-3.5 text-emerald-400" strokeWidth={1.75} />}
          label="OLED Burn-In Care"
          checked={settings.oledCare.enabled}
          onToggle={(v) => patchOled({ enabled: v })}
        />

        {settings.oledCare.enabled && (
          <>
            <ToggleRow
              icon={<Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />}
              label="Micro Pixel Shift (±2px)"
              checked={settings.oledCare.pixelShift}
              onToggle={(v) => patchOled({ pixelShift: v })}
            />

            <div className="flex items-center justify-between gap-2">
              <span className="text-[12px] font-medium">Idle Protection</span>
              <div className="flex rounded-full bg-black/25 p-0.5">
                {IDLE_MODES.map(({ id, label }) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => patchOled({ idleBehavior: id })}
                    className="cursor-pointer rounded-full px-2 py-0.5 text-[11px] font-semibold transition-colors"
                    style={{
                      backgroundColor:
                        settings.oledCare.idleBehavior === id
                          ? "var(--island-surface-active)"
                          : "transparent",
                      color:
                        settings.oledCare.idleBehavior === id
                          ? "var(--island-text-primary)"
                          : "var(--island-text-secondary)",
                    }}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            {settings.oledCare.idleBehavior !== "off" && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11.5px] text-[var(--island-text-secondary)]">
                  Idle Timeout
                </span>
                <div className="flex gap-1">
                  {[15, 30, 60].map((secs) => (
                    <button
                      key={secs}
                      type="button"
                      onClick={() => patchOled({ idleTimeoutSecs: secs })}
                      className="font-mono-tabular cursor-pointer rounded-md px-2 py-0.5 text-[11px] font-semibold"
                      style={{
                        backgroundColor:
                          settings.oledCare.idleTimeoutSecs === secs
                            ? "var(--island-surface-active)"
                            : "transparent",
                        color:
                          settings.oledCare.idleTimeoutSecs === secs
                            ? "var(--island-text-primary)"
                            : "var(--island-text-muted)",
                      }}
                    >
                      {secs}s
                    </button>
                  ))}
                </div>
              </div>
            )}
          </>
        )}

        {/* Scale slider */}
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between text-[12px]">
            <span className="font-medium">Scale</span>
            <span className="font-mono-tabular text-[11px] text-[var(--island-text-secondary)]">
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
      </div>

      {/* Right column: Behavior, Media & System */}
      <div
        className="island-scroll flex flex-col justify-between gap-2.5 overflow-y-auto rounded-[16px] p-3"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="flex flex-col gap-2.5">
          <div className="text-[10.5px] font-bold tracking-[0.06em] text-[var(--island-text-secondary)] uppercase">
            Display & Media
          </div>

          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="monitor-select"
              className="inline-flex items-center gap-1.5 text-[12px] font-medium"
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
              className="h-7 max-w-[175px] cursor-pointer rounded-[8px] px-2 text-[11.5px] outline-none"
              style={{
                backgroundColor: "var(--island-shell)",
                color: "var(--island-text-primary)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <option value="">Primary (Auto)</option>
              {monitors.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name} ({m.width}×{m.height})
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 text-[12px] font-medium">
              <Cat className="h-3.5 w-3.5 text-[var(--island-text-secondary)]" strokeWidth={1.75} />
              Pill Character
            </span>
            <div className="flex rounded-full bg-black/25 p-0.5">
              {(["none", "cat"] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => patch({ character: mode })}
                  className="cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                  style={{
                    backgroundColor:
                      settings.character === mode
                        ? "var(--island-surface-active)"
                        : "transparent",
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

          <ToggleRow
            icon={<Waves className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Audio Liquid Wave"
            checked={settings.liquidWaveEnabled}
            onToggle={(v) => patch({ liquidWaveEnabled: v })}
          />

          <ToggleRow
            icon={<Music className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Synced Lyrics (Cached)"
            checked={settings.syncedLyricsEnabled}
            onToggle={(v) => patch({ syncedLyricsEnabled: v })}
          />

          <ToggleRow
            icon={<Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Auto-hide Fullscreen"
            checked={settings.autoHideFullscreen}
            onToggle={(v) => patch({ autoHideFullscreen: v })}
          />

          <ToggleRow
            icon={<Power className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Launch at Sign-In"
            checked={settings.launchAtLogin}
            onToggle={(v) => patch({ launchAtLogin: v })}
          />
        </div>

        <button
          type="button"
          onClick={onQuit}
          className="flex h-7 w-full shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-[9px] text-[11.5px] font-semibold transition-opacity hover:opacity-90"
          style={{
            backgroundColor: "color-mix(in srgb, var(--island-danger) 16%, transparent)",
            color: "var(--island-danger)",
            border: "1px solid color-mix(in srgb, var(--island-danger) 30%, transparent)",
          }}
        >
          <Power className="h-3.5 w-3.5" strokeWidth={1.85} />
          Quit Island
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
      <span className="inline-flex items-center gap-1.5 text-[12px] font-medium text-[var(--island-text-primary)]">
        <span className="text-[var(--island-text-secondary)]">{icon}</span>
        {label}
      </span>
      <span
        className="relative inline-flex h-[18px] w-8 shrink-0 items-center rounded-full transition-colors duration-150"
        style={{
          backgroundColor: checked ? "var(--island-ok)" : "var(--island-surface-active)",
        }}
      >
        <span
          className="h-3 w-3 rounded-full bg-white shadow transition-transform duration-150"
          style={{ transform: checked ? "translateX(17px)" : "translateX(3px)" }}
        />
      </span>
    </button>
  );
}
