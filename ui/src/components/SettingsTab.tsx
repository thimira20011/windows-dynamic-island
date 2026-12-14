import {
  ArrowUpDown,
  Cat,
  Clock,
  Download,
  ExternalLink,
  Keyboard,
  Loader2,
  Monitor,
  Music,
  Palette,
  PanelTop,
  Power,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Thermometer,
  Waves,
} from "lucide-react";
import { useEffect, useState } from "react";
import type {
  IslandSettings,
  MonitorDescriptor,
  OledIdleBehavior,
  SurfaceMaterial,
  TabBarProtection,
  UpdateInfo,
} from "../types";
import { FluidSlider } from "./FluidSlider";

interface SettingsTabProps {
  settings: IslandSettings;
  monitors: MonitorDescriptor[];
  updateInfo: UpdateInfo | null;
  checkingUpdate: boolean;
  updateProgress: number | null;
  updateError: string | null;
  onChange: (next: IslandSettings) => void;
  onCheckUpdate: () => void;
  onInstallUpdate: () => void;
  onOpenRelease: () => void;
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
    swatch: "linear-gradient(135deg, #ffffff, #cbd5e1)",
  },
];

const IDLE_MODES: ReadonlyArray<{ id: OledIdleBehavior; label: string }> = [
  { id: "off", label: "Off" },
  { id: "dim", label: "Dim" },
  { id: "stealthCollapse", label: "Stealth" },
];

const TAB_PROTECTION_MODES: ReadonlyArray<{
  id: TabBarProtection;
  label: string;
  hint: string;
}> = [
  {
    id: "smartDodge",
    label: "Dodge",
    hint: "Retracts when cursor nears browser tabs; bump top 4px edge to open.",
  },
  {
    id: "reserveTopSpace",
    label: "Reserve",
    hint: "Reserves a top screen margin so maximized windows sit below the pill.",
  },
  {
    id: "autoTuckBrowsers",
    label: "Tuck",
    hint: "Stays a 4px top sliver while a maximized browser is focused.",
  },
  {
    id: "off",
    label: "Off",
    hint: "Always keep compact pill visible (hold Alt anytime to click through).",
  },
];

export function SettingsTab({
  settings,
  monitors,
  updateInfo,
  checkingUpdate,
  updateProgress,
  updateError,
  onChange,
  onCheckUpdate,
  onInstallUpdate,
  onOpenRelease,
  onQuit,
}: SettingsTabProps) {
  const [opacityDraft, setOpacityDraft] = useState(settings.glassOpacity);
  const [scaleDraft, setScaleDraft] = useState(settings.scale);

  useEffect(() => {
    setOpacityDraft(settings.glassOpacity);
  }, [settings.glassOpacity]);

  useEffect(() => {
    setScaleDraft(settings.scale);
  }, [settings.scale]);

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
            <span
              className="rounded-full px-2 py-[1px] text-[10.5px] font-semibold"
              style={{
                backgroundColor: "var(--island-badge-ok-bg)",
                color: "var(--island-badge-ok-fg)",
              }}
            >
              OLED Safe
            </span>
          )}
        </div>

        {/* Surface Material Picker with live preview swatches */}
        <div
          className="grid grid-cols-3 gap-1.5 rounded-[11px] p-1"
          style={{ backgroundColor: "var(--island-trough)" }}
        >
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
                    followSystemTheme: false,
                  })
                }
                className="island-focus-ring flex cursor-pointer items-center justify-center gap-1.5 rounded-[8px] py-1.5 text-[10.5px] font-semibold transition-all duration-150"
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
                  className="h-2.5 w-2.5 shrink-0 rounded-full"
                  style={{
                    background: swatch,
                    border: "1px solid var(--island-hairline)",
                  }}
                />
                {label}
              </button>
            );
          })}
        </div>

        <ToggleRow
          icon={<Palette className="h-3.5 w-3.5" strokeWidth={1.75} />}
          label="Follow Windows Theme"
          checked={settings.followSystemTheme}
          onToggle={(v) => patch({ followSystemTheme: v })}
        />

        {/* Manual Liquid Glass Transparency Slider (live CSS preview, commit-only SQLite write) */}
        <div className="flex items-center gap-2.5">
          <span className="shrink-0 text-[11.5px] font-medium text-[var(--island-text-primary)]">
            Glass Opacity
          </span>
          <FluidSlider
            value={settings.surface === "oledBlack" ? 1 : opacityDraft}
            min={0.25}
            max={0.96}
            step={0.01}
            wheelStep={0.04}
            ariaLabel="Liquid Glass Opacity"
            accentColor="var(--island-accent-dynamic)"
            onChange={(nextOpacity) => {
              setOpacityDraft(nextOpacity);
              document.documentElement.style.setProperty(
                "--island-glass-opacity",
                String(nextOpacity)
              );
              if (settings.surface === "oledBlack") {
                document.documentElement.setAttribute("data-surface", "liquidGlassDark");
              }
            }}
            onCommit={(finalOpacity) =>
              patch({
                glassOpacity: finalOpacity,
                ...(settings.surface === "oledBlack"
                  ? { surface: "liquidGlassDark", theme: "dark" }
                  : {}),
              })
            }
          />
          <span className="font-mono-tabular w-11 text-right text-[10.5px] text-[var(--island-text-secondary)]">
            {settings.surface === "oledBlack" && opacityDraft === settings.glassOpacity
              ? "OLED"
              : `${Math.round(opacityDraft * 100)}%`}
          </span>
        </div>

        <ToggleRow
          icon={
            <ShieldCheck
              className="h-3.5 w-3.5"
              style={{ color: "var(--island-ok)" }}
              strokeWidth={1.85}
            />
          }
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
              <div
                className="flex rounded-full p-0.5"
                style={{ backgroundColor: "var(--island-trough)" }}
              >
                {IDLE_MODES.map(({ id, label }) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => patchOled({ idleBehavior: id })}
                    className="island-focus-ring cursor-pointer rounded-full px-2 py-0.5 text-[11px] font-semibold transition-colors"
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
                      className="island-focus-ring font-mono-tabular cursor-pointer rounded-md px-2 py-0.5 text-[11px] font-semibold"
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

        {/* Custom Non-Focus-Stealing Scale Slider (commit-only SQLite persistence) */}
        <div className="flex items-center gap-2.5 pt-0.5">
          <span className="shrink-0 text-[12px] font-medium">Scale</span>
          <FluidSlider
            value={scaleDraft}
            min={0.85}
            max={1.15}
            step={0.05}
            wheelStep={0.05}
            ariaLabel="Island Scale"
            accentColor="var(--island-accent-dynamic)"
            onChange={(nextScale) => setScaleDraft(nextScale)}
            onCommit={(finalScale) => patch({ scale: finalScale })}
          />
          <span className="font-mono-tabular w-9 text-right text-[11px] text-[var(--island-text-secondary)]">
            {Math.round(scaleDraft * 100)}%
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
              className="island-focus-ring h-7 max-w-[175px] cursor-pointer rounded-[8px] px-2 text-[11.5px] outline-none"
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

          {/* Browser Tab Bar Protection */}
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 text-[12px] font-medium">
                <PanelTop
                  className="h-3.5 w-3.5 text-[var(--island-text-secondary)]"
                  strokeWidth={1.75}
                />
                Browser Tabs
              </span>
              <div
                className="flex rounded-full p-0.5"
                style={{ backgroundColor: "var(--island-trough)" }}
              >
                {TAB_PROTECTION_MODES.map(({ id, label }) => {
                  const active = settings.tabBarProtection === id;
                  return (
                    <button
                      key={id}
                      type="button"
                      onClick={() => patch({ tabBarProtection: id })}
                      className="island-focus-ring cursor-pointer rounded-full px-2 py-0.5 text-[10.5px] font-semibold transition-colors"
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
            </div>
            <p className="text-[10.5px] leading-[1.35] text-[var(--island-text-muted)]">
              {
                (
                  TAB_PROTECTION_MODES.find((m) => m.id === settings.tabBarProtection) ??
                  TAB_PROTECTION_MODES[0]
                ).hint
              }
            </p>
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 text-[12px] font-medium">
              <Cat className="h-3.5 w-3.5 text-[var(--island-text-secondary)]" strokeWidth={1.75} />
              Pill Character
            </span>
            <div
              className="flex rounded-full p-0.5"
              style={{ backgroundColor: "var(--island-trough)" }}
            >
              {(["none", "cat"] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => patch({ character: mode })}
                  className="island-focus-ring cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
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

          {/* Compact Clock (24h/12h) & Temperature (°C/°F) format selectors */}
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 text-[12px] font-medium">
              <Clock className="h-3.5 w-3.5 text-[var(--island-text-secondary)]" strokeWidth={1.75} />
              Clock & Temp
            </span>
            <div className="flex items-center gap-1.5">
              <div
                className="flex rounded-full p-0.5"
                style={{ backgroundColor: "var(--island-trough)" }}
              >
                {([true, false] as const).map((is24h) => (
                  <button
                    key={is24h ? "24h" : "12h"}
                    type="button"
                    onClick={() => patch({ use24HourClock: is24h })}
                    className="island-focus-ring cursor-pointer rounded-full px-2 py-0.5 text-[10.5px] font-semibold"
                    style={{
                      backgroundColor:
                        settings.use24HourClock === is24h
                          ? "var(--island-surface-active)"
                          : "transparent",
                      color:
                        settings.use24HourClock === is24h
                          ? "var(--island-text-primary)"
                          : "var(--island-text-secondary)",
                    }}
                  >
                    {is24h ? "24h" : "12h"}
                  </button>
                ))}
              </div>
              <div
                className="flex rounded-full p-0.5"
                style={{ backgroundColor: "var(--island-trough)" }}
              >
                {([false, true] as const).map((useF) => (
                  <button
                    key={useF ? "F" : "C"}
                    type="button"
                    onClick={() => patch({ useFahrenheit: useF })}
                    className="island-focus-ring inline-flex cursor-pointer items-center gap-0.5 rounded-full px-2 py-0.5 text-[10.5px] font-semibold"
                    style={{
                      backgroundColor:
                        settings.useFahrenheit === useF
                          ? "var(--island-surface-active)"
                          : "transparent",
                      color:
                        settings.useFahrenheit === useF
                          ? "var(--island-text-primary)"
                          : "var(--island-text-secondary)",
                    }}
                  >
                    <Thermometer className="h-2.5 w-2.5 opacity-75" />
                    {useF ? "°F" : "°C"}
                  </button>
                ))}
              </div>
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
              className="island-focus-ring h-7 max-w-[140px] cursor-pointer rounded-[8px] px-2 text-[11.5px] outline-none"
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

          <div className="flex flex-col gap-1">
            <ToggleRow
              icon={<Keyboard className="h-3.5 w-3.5" strokeWidth={1.75} />}
              label="Quick Tool Hotkeys"
              checked={settings.quickToolHotkeys}
              onToggle={(v) => patch({ quickToolHotkeys: v })}
            />
            {settings.quickToolHotkeys && (
              <p className="font-mono-tabular text-[10px] leading-[1.35] text-[var(--island-text-muted)]">
                Alt+Shift+S Area · O OCR · M Mic · V Clip
              </p>
            )}
          </div>

          <ToggleRow
            icon={<Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Caps Lock / BT Pill HUD"
            checked={settings.statusHudEnabled}
            onToggle={(v) => patch({ statusHudEnabled: v })}
          />

          <ToggleRow
            icon={<Power className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Launch at Sign-In"
            checked={settings.launchAtLogin}
            onToggle={(v) => patch({ launchAtLogin: v })}
          />

          <ToggleRow
            icon={<RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />}
            label="Auto-Check Updates"
            checked={settings.autoCheckUpdates}
            onToggle={(v) => patch({ autoCheckUpdates: v })}
          />

          {/* Built-in SHA-256 Verified GitHub Releases Updater */}
          <div
            className="mt-0.5 flex flex-col gap-1.5 rounded-[11px] p-2"
            style={{
              backgroundColor: updateInfo?.updateAvailable
                ? "var(--island-badge-ok-bg)"
                : "var(--island-card-subtle)",
              border: updateInfo?.updateAvailable
                ? "1px solid var(--island-badge-ok-border)"
                : "1px solid var(--island-hairline)",
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="font-mono-tabular text-[11px] font-semibold text-[var(--island-text-primary)]">
                  {updateInfo?.updateAvailable
                    ? `Update v${updateInfo.latestVersion} ready`
                    : `v${updateInfo?.currentVersion ?? "1.3.0"} · Up to date`}
                </div>
                {updateInfo?.updateAvailable && updateInfo.notesSummary && (
                  <div className="truncate text-[10.5px] text-[var(--island-text-muted)]">
                    {updateInfo.notesSummary}
                  </div>
                )}
              </div>

              {updateInfo?.updateAvailable && updateInfo.downloadUrl ? (
                <button
                  type="button"
                  disabled={updateProgress !== null}
                  onClick={onInstallUpdate}
                  className="island-focus-ring inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-lg px-2.5 py-1 text-[10.5px] font-bold text-white transition-opacity hover:opacity-90 disabled:opacity-50"
                  style={{ backgroundColor: "var(--island-ok)" }}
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
                <div className="flex shrink-0 items-center gap-1">
                  {updateInfo?.updateAvailable && (
                    <button
                      type="button"
                      onClick={onOpenRelease}
                      className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface-active)] px-2 py-1 text-[10.5px] font-semibold text-[var(--island-text-primary)] hover:opacity-90"
                      title="Open GitHub Release page"
                    >
                      <ExternalLink className="h-3 w-3" />
                      Release
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={checkingUpdate}
                    onClick={onCheckUpdate}
                    className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface-active)] px-2 py-1 text-[10.5px] font-semibold text-[var(--island-text-primary)] hover:opacity-90 disabled:opacity-45"
                  >
                    <RefreshCw className={`h-3 w-3 ${checkingUpdate ? "animate-spin" : ""}`} />
                    Check
                  </button>
                </div>
              )}
            </div>

            {updateInfo?.updateAvailable && !updateInfo.downloadUrl && !updateError && (
              <div className="text-[10.5px] leading-[1.35] text-[var(--island-text-muted)]">
                {updateInfo.installKind === "machineMsi"
                  ? "Waiting for the .msi installer asset to finish publishing. Click Check shortly or open the Release page."
                  : updateInfo.installKind === "userNsis"
                    ? "Waiting for the setup installer asset to finish publishing. Click Check shortly or open the Release page."
                    : "Release binary is still publishing. Click Check shortly or open the Release page."}
              </div>
            )}

            {updateError && (
              <div
                className="flex items-start justify-between gap-2 rounded-lg px-2 py-1.5 text-[10.5px] leading-[1.35]"
                style={{
                  backgroundColor: "var(--island-badge-danger-bg)",
                  color: "var(--island-badge-danger-fg)",
                  border: "1px solid var(--island-badge-danger-border)",
                }}
              >
                <span className="min-w-0 break-words">{updateError}</span>
                <button
                  type="button"
                  onClick={onOpenRelease}
                  className="island-focus-ring inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-bold underline"
                >
                  <ExternalLink className="h-2.5 w-2.5" />
                  Release
                </button>
              </div>
            )}

            {updateProgress !== null && (
              <div
                className="h-1 overflow-hidden rounded-full"
                style={{ backgroundColor: "var(--island-track)" }}
              >
                <div
                  className="h-full rounded-full transition-all duration-150"
                  style={{
                    width: `${Math.max(4, updateProgress)}%`,
                    backgroundColor: "var(--island-ok)",
                  }}
                />
              </div>
            )}
          </div>
        </div>

        <button
          type="button"
          onClick={onQuit}
          className="island-focus-ring flex h-8 w-full shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-[10px] text-[11.5px] font-semibold transition-all hover:opacity-90 active:scale-[0.98]"
          style={{
            backgroundColor: "var(--island-badge-danger-bg)",
            color: "var(--island-badge-danger-fg)",
            border: "1px solid var(--island-badge-danger-border)",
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
      role="switch"
      aria-checked={checked}
      onClick={() => onToggle(!checked)}
      className="island-focus-ring flex w-full cursor-pointer items-center justify-between gap-2 rounded-md text-left"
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
