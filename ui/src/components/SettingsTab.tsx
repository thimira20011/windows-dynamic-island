import {
  ArrowUpDown,
  Cat,
  Download,
  Keyboard,
  Loader2,
  Monitor,
  Music,
  Power,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Waves,
} from "lucide-react";
import type {
  IslandSettings,
  MonitorDescriptor,
  OledIdleBehavior,
  SurfaceMaterial,
  UpdateInfo,
} from "../types";
import { FluidSlider } from "./FluidSlider";

interface SettingsTabProps {
  settings: IslandSettings;
  monitors: MonitorDescriptor[];
  updateInfo: UpdateInfo | null;
  checkingUpdate: boolean;
  updateProgress: number | null;
  onChange: (next: IslandSettings) => void;
  onCheckUpdate: () => void;
  onInstallUpdate: () => void;
  onQuit: () => void;
}

const SURFACES: ReadonlyArray<{
  id: SurfaceMaterial;
  label: string;
  swatch: string;
}> = [
  { id: "oledBlack", label: "OLED Black", swatch: "#000000" },
  {
    id: "liquidGlassDark",
    label: "Liquid Glass",
    swatch: "linear-gradient(135deg, #2b3245, #0e121b)",
  },
  {
    id: "frostedLight",
    label: "Daylight",
    swatch: "linear-gradient(135deg, #ffffff, #d9e0ec)",
  },
];

const IDLE_MODES: ReadonlyArray<{ id: OledIdleBehavior; label: string }> = [
  { id: "off", label: "Off" },
  { id: "dim", label: "Dim" },
  { id: "stealthCollapse", label: "Stealth" },
];

export function SettingsTab({
  settings,
  monitors,
  updateInfo,
  checkingUpdate,
  updateProgress,
  onChange,
  onCheckUpdate,
  onInstallUpdate,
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
    <div className="tab-enter grid h-[264px] grid-cols-2 gap-2.5">
      {/* Left column: Surface Material & Hardware OLED Burn-In Care */}
      <div
        className="island-scroll flex flex-col gap-2.5 overflow-y-auto rounded-[17px] p-3.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="flex items-center justify-between">
          <span className="text-[10.5px] font-bold tracking-[0.07em] text-[var(--island-text-secondary)] uppercase">
            Surface & OLED Care
          </span>
          {settings.oledCare.enabled && (
            <span className="rounded-full bg-emerald-500/15 px-2 py-[1px] text-[10px] font-semibold text-emerald-400">
              OLED Safe
            </span>
          )}
        </div>

        {/* Surface Material Picker with live preview swatches */}
        <div className="grid grid-cols-3 gap-1.5 rounded-[11px] bg-black/25 p-1">
          {SURFACES.map(({ id, label, swatch }) => {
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
                className="flex cursor-pointer items-center justify-center gap-1.5 rounded-[8px] py-1.5 text-[10.5px] font-semibold transition-all duration-150"
                style={{
                  backgroundColor: active
                    ? "var(--island-surface-active)"
                    : "transparent",
                  color: active
                    ? "var(--island-text-primary)"
                    : "var(--island-text-secondary)",
                }}
              >
                <span
                  className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-white/25"
                  style={{ background: swatch }}
                />
                {label}
              </button>
            );
          })}
        </div>

        {/* Manual Liquid Glass Transparency Slider (auto-switches from OLED Black if dragged) */}
        <div className="flex items-center gap-2.5">
          <span className="shrink-0 text-[11.5px] font-medium text-[var(--island-text-primary)]">
            Glass Opacity
          </span>
          <FluidSlider
            value={settings.surface === "oledBlack" ? 1 : settings.glassOpacity}
            min={0.25}
            max={0.96}
            step={0.01}
            ariaLabel="Liquid Glass Opacity"
            accentColor="var(--island-accent-dynamic)"
            onChange={(nextOpacity) =>
              patch({
                glassOpacity: nextOpacity,
                ...(settings.surface === "oledBlack"
                  ? { surface: "liquidGlassDark", theme: "dark" }
                  : {}),
              })
            }
          />
          <span className="font-mono-tabular w-11 text-right text-[10.5px] text-[var(--island-text-secondary)]">
            {settings.surface === "oledBlack"
              ? "OLED"
              : `${Math.round(settings.glassOpacity * 100)}%`}
          </span>
        </div>

        <ToggleRow
          icon={<ShieldCheck className="h-3.5 w-3.5 text-emerald-400" strokeWidth={1.85} />}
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
              <span className="text-[12px] font-medium">Idle Mode</span>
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

        {/* Custom Non-Focus-Stealing Scale Slider */}
        <div className="flex items-center gap-2.5 pt-0.5">
          <span className="shrink-0 text-[12px] font-medium">Scale</span>
          <FluidSlider
            value={settings.scale}
            min={0.85}
            max={1.15}
            step={0.05}
            ariaLabel="Island Scale"
            accentColor="var(--island-accent-dynamic)"
            onChange={(nextScale) => patch({ scale: nextScale })}
          />
          <span className="font-mono-tabular w-9 text-right text-[11px] text-[var(--island-text-secondary)]">
            {Math.round(settings.scale * 100)}%
          </span>
        </div>
      </div>

      {/* Right column: Display, Media & System */}
      <div
        className="island-scroll flex flex-col justify-between gap-2.5 overflow-y-auto rounded-[17px] p-3.5"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="flex flex-col gap-2.5">
          <div className="text-[10.5px] font-bold tracking-[0.07em] text-[var(--island-text-secondary)] uppercase">
            Display & Media
          </div>

          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="monitor-select"
              className="inline-flex items-center gap-1.5 text-[12px] font-medium"
            >
              <Monitor
                className="h-3.5 w-3.5 text-[var(--island-text-secondary)]"
                strokeWidth={1.75}
              />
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
                backgroundColor: "var(--island-popover)",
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
            icon={<ArrowUpDown className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Network Speed (↓/↑)"
            checked={settings.showNetworkSpeed}
            onToggle={(v) => patch({ showNetworkSpeed: v })}
          />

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

          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="shortcut-select"
              className="inline-flex items-center gap-1.5 text-[12px] font-medium"
            >
              <Keyboard
                className="h-3.5 w-3.5 text-[var(--island-text-secondary)]"
                strokeWidth={1.75}
              />
              Command Key
            </label>
            <select
              id="shortcut-select"
              value={settings.commandShortcut}
              onChange={(e) => patch({ commandShortcut: e.target.value })}
              className="h-7 max-w-[140px] cursor-pointer rounded-[8px] px-2 text-[11.5px] outline-none"
              style={{
                backgroundColor: "var(--island-popover)",
                color: "var(--island-text-primary)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <option value="alt+space">Alt + Space</option>
              <option value="ctrl+space">Ctrl + Space</option>
              <option value="ctrl+shift+space">Ctrl + Shift + Space</option>
              <option value="alt+k">Alt + K</option>
              <option value="off">Disabled</option>
            </select>
          </div>

          <ToggleRow
            icon={<Power className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Launch at Sign-In"
            checked={settings.launchAtLogin}
            onToggle={(v) => patch({ launchAtLogin: v })}
          />

          {/* Built-in GitHub Releases Updater */}
          <div
            className="mt-0.5 flex flex-col gap-1.5 rounded-[11px] p-2"
            style={{
              backgroundColor: updateInfo?.updateAvailable
                ? "rgba(52, 211, 153, 0.1)"
                : "rgba(255, 255, 255, 0.03)",
              border: updateInfo?.updateAvailable
                ? "1px solid rgba(52, 211, 153, 0.35)"
                : "1px solid var(--island-hairline)",
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="font-mono-tabular text-[11px] font-semibold text-[var(--island-text-primary)]">
                  {updateInfo?.updateAvailable
                    ? `Update v${updateInfo.latestVersion} ready`
                    : `v${updateInfo?.currentVersion ?? "1.0.0"} · Up to date`}
                </div>
                {updateInfo?.updateAvailable && updateInfo.notesSummary && (
                  <div className="truncate text-[10px] text-[var(--island-text-muted)]">
                    {updateInfo.notesSummary}
                  </div>
                )}
              </div>

              {updateInfo?.updateAvailable && updateInfo.downloadUrl ? (
                <button
                  type="button"
                  disabled={updateProgress !== null}
                  onClick={onInstallUpdate}
                  className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-lg bg-emerald-500 px-2.5 py-1 text-[10.5px] font-bold text-black hover:bg-emerald-400 disabled:opacity-50"
                >
                  {updateProgress !== null ? (
                    <>
                      <Loader2 className="h-3 w-3 animate-spin" />
                      {updateProgress}%
                    </>
                  ) : (
                    <>
                      <Download className="h-3 w-3" />
                      Update
                    </>
                  )}
                </button>
              ) : (
                <button
                  type="button"
                  disabled={checkingUpdate}
                  onClick={onCheckUpdate}
                  className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface-active)] px-2 py-1 text-[10.5px] font-semibold text-[var(--island-text-primary)] hover:opacity-90 disabled:opacity-45"
                >
                  <RefreshCw className={`h-3 w-3 ${checkingUpdate ? "animate-spin" : ""}`} />
                  Check
                </button>
              )}
            </div>

            {updateProgress !== null && (
              <div className="h-1 overflow-hidden rounded-full bg-white/10">
                <div
                  className="h-full rounded-full bg-emerald-400 transition-all duration-150"
                  style={{ width: `${Math.max(4, updateProgress)}%` }}
                />
              </div>
            )}
          </div>
        </div>

        <button
          type="button"
          onClick={onQuit}
          className="flex h-8 w-full shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-[10px] text-[11.5px] font-semibold transition-all hover:opacity-90 active:scale-[0.98]"
          style={{
            backgroundColor: "color-mix(in srgb, var(--island-danger) 15%, transparent)",
            color: "var(--island-danger)",
            border: "1px solid color-mix(in srgb, var(--island-danger) 28%, transparent)",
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
        className="relative inline-flex h-[18px] w-8 shrink-0 items-center rounded-full transition-colors duration-200"
        style={{
          backgroundColor: checked ? "var(--island-ok)" : "var(--island-surface-active)",
        }}
      >
        <span
          className="h-3 w-3 rounded-full bg-white shadow transition-transform duration-200"
          style={{ transform: checked ? "translateX(17px)" : "translateX(3px)" }}
        />
      </span>
    </button>
  );
}
