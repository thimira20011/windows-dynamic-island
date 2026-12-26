import {
  AppWindow,
  Calculator,
  Copy,
  Search,
  Terminal,
  X,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  copyPlainText,
  evalCommandCalc,
  launchCommandApp,
  searchCommandApps,
} from "../lib/bridge";
import type { CalcResult, CommandAppEntry } from "../types";

export interface SlashCommandItem {
  cmd: string;
  label: string;
  hint: string;
}

const SLASH_COMMANDS: readonly SlashCommandItem[] = [
  { cmd: "/area", label: "Area Screenshot", hint: "Capture & annotate a region" },
  { cmd: "/fullscreen", label: "Full-Screen Screenshot", hint: "Capture monitor & annotate" },
  { cmd: "/ocr", label: "Screen Text (OCR)", hint: "Extract text offline via Windows OCR" },
  { cmd: "/qr", label: "Scan QR Code", hint: "Decode QR code from screen" },
  { cmd: "/color", label: "Color Picker", hint: "Magnified screen HEX/RGB/HSL loupe" },
  { cmd: "/record", label: "Record Screen", hint: "Record MP4 or GIF" },
  { cmd: "/dark", label: "Windows Dark Mode", hint: "Switch Windows theme to Dark" },
  { cmd: "/light", label: "Windows Light Mode", hint: "Switch Windows theme to Light" },
  { cmd: "/awake", label: "Keep Awake (Caffeine)", hint: "Toggle screen & PC sleep prevention" },
  { cmd: "/audio", label: "Switch Audio Output", hint: "Cycle Speakers ↔ Headphones" },
  { cmd: "/timer", label: "Notes & Timer", hint: "Jump to Pomodoro & Reminders" },
  { cmd: "/clip", label: "Clipboard History", hint: "Jump to Clipboard tab" },
  { cmd: "/weather", label: "Weather Forecast", hint: "Jump to Open-Meteo Weather" },
  { cmd: "/ai", label: "AI Chat", hint: "Jump to local/BYOK AI assistant" },
  { cmd: "/toggles", label: "Quick Toggles", hint: "Wi-Fi, Bluetooth, Brightness" },
];

interface CommandBarModalProps {
  open: boolean;
  onClose: () => void;
  onExecuteSlash: (cmd: string) => void;
  onNotice: (msg: string) => void;
}

export function CommandBarModal({
  open,
  onClose,
  onExecuteSlash,
  onNotice,
}: CommandBarModalProps) {
  const [query, setQuery] = useState("");
  const [calc, setCalc] = useState<CalcResult | null>(null);
  const [apps, setApps] = useState<CommandAppEntry[]>([]);
  const [activeIdx, setActiveIdx] = useState(0);

  useEffect(() => {
    if (!open) {
      setQuery("");
      setCalc(null);
      setActiveIdx(0);
      return;
    }
    let active = true;
    const trimmed = query.trim();
    void evalCommandCalc(trimmed).then((res) => {
      if (active) setCalc(res);
    });
    if (!trimmed.startsWith("/")) {
      void searchCommandApps(trimmed).then((list) => {
        if (active) setApps(list);
      });
    } else {
      setApps([]);
    }
    setActiveIdx(0);
    return () => {
      active = false;
    };
  }, [open, query]);

  const filteredSlash = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return SLASH_COMMANDS.slice(0, 5);
    return SLASH_COMMANDS.filter(
      (s) => s.cmd.includes(q) || s.label.toLowerCase().includes(q)
    );
  }, [query]);

  type Row =
    | { kind: "calc"; res: CalcResult }
    | { kind: "slash"; item: SlashCommandItem }
    | { kind: "app"; app: CommandAppEntry };

  const rows: Row[] = useMemo(() => {
    const out: Row[] = [];
    if (calc) out.push({ kind: "calc", res: calc });
    if (query.trim().startsWith("/")) {
      for (const item of filteredSlash) out.push({ kind: "slash", item });
    } else {
      for (const app of apps.slice(0, 6)) out.push({ kind: "app", app });
      for (const item of filteredSlash.slice(0, 4)) out.push({ kind: "slash", item });
    }
    return out;
  }, [calc, apps, filteredSlash, query]);

  const runRow = (row: Row | undefined) => {
    if (!row) return;
    if (row.kind === "calc") {
      void copyPlainText(row.res.formatted).then(() =>
        onNotice(`Copied ${row.res.formatted}`)
      );
      onClose();
    } else if (row.kind === "slash") {
      onClose();
      onExecuteSlash(row.item.cmd);
    } else {
      onClose();
      void launchCommandApp(row.app.path).catch((e) => onNotice(String(e)));
    }
  };

  if (!open) return null;

  return (
    <div
      className="tab-enter absolute inset-0 z-40 flex flex-col rounded-[22px] p-3.5"
      style={{
        backgroundColor: "var(--island-popover)",
        backdropFilter: "blur(20px)",
      }}
    >
      <div
        className="flex items-center gap-2.5 rounded-[13px] px-3 py-2"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-badge-info-border)",
        }}
      >
        <Search className="h-4 w-4 shrink-0" style={{ color: "var(--island-accent-sky)" }} />
        <input
          type="text"
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              onClose();
            } else if (e.key === "ArrowDown") {
              e.preventDefault();
              setActiveIdx((i) => Math.min(rows.length - 1, i + 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActiveIdx((i) => Math.max(0, i - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              runRow(rows[activeIdx]);
            }
          }}
          placeholder='Search apps, calculate ("sqrt(144)*3", "100 c to f"), or type /command...'
          className="min-w-0 flex-1 bg-transparent text-[12.5px] text-[var(--island-text-primary)] outline-none placeholder:text-[var(--island-text-muted)]"
        />
        <button
          type="button"
          onClick={onClose}
          className="island-focus-ring cursor-pointer rounded-md p-1 text-[var(--island-text-muted)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
          title="Close (Esc)"
          aria-label="Close command bar"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="no-scrollbar mt-2.5 flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto">
        {rows.length === 0 ? (
          <div className="py-10 text-center text-xs text-[var(--island-text-muted)]">
            No matching apps or commands
          </div>
        ) : (
          rows.map((row, idx) => {
            const active = idx === activeIdx;
            if (row.kind === "calc") {
              return (
                <button
                  key="calc-row"
                  type="button"
                  onMouseEnter={() => setActiveIdx(idx)}
                  onClick={() => runRow(row)}
                  className="flex cursor-pointer items-center justify-between rounded-[11px] px-3 py-2 text-left transition-colors"
                  style={{
                    backgroundColor: active
                      ? "var(--island-badge-info-bg)"
                      : "var(--island-card-subtle)",
                    border: "1px solid var(--island-badge-info-border)",
                  }}
                >
                  <div className="flex items-center gap-2.5">
                    <Calculator
                      className="h-4 w-4"
                      style={{ color: "var(--island-accent-sky)" }}
                    />
                    <span className="font-mono-tabular text-[15px] font-bold text-[var(--island-text-primary)]">
                      = {row.res.formatted}
                    </span>
                  </div>
                  <span
                    className="inline-flex items-center gap-1 text-[10.5px] font-medium"
                    style={{ color: "var(--island-badge-info-fg)" }}
                  >
                    <Copy className="h-3 w-3" />
                    Enter to copy
                  </span>
                </button>
              );
            }
            if (row.kind === "slash") {
              return (
                <button
                  key={row.item.cmd}
                  type="button"
                  onMouseEnter={() => setActiveIdx(idx)}
                  onClick={() => runRow(row)}
                  className="flex cursor-pointer items-center justify-between rounded-[10px] px-3 py-2 text-left transition-colors"
                  style={{
                    backgroundColor: active ? "var(--island-surface-active)" : "transparent",
                  }}
                >
                  <div className="flex items-center gap-2.5">
                    <Terminal
                      className="h-3.5 w-3.5"
                      style={{ color: "var(--island-accent-emerald)" }}
                    />
                    <span
                      className="font-mono-tabular text-[11.5px] font-semibold"
                      style={{ color: "var(--island-accent-emerald)" }}
                    >
                      {row.item.cmd}
                    </span>
                    <span className="text-[12px] font-medium text-[var(--island-text-primary)]">
                      {row.item.label}
                    </span>
                  </div>
                  <span className="text-[10.5px] text-[var(--island-text-muted)]">
                    {row.item.hint}
                  </span>
                </button>
              );
            }
            return (
              <button
                key={row.app.path}
                type="button"
                onMouseEnter={() => setActiveIdx(idx)}
                onClick={() => runRow(row)}
                className="flex cursor-pointer items-center justify-between rounded-[10px] px-3 py-2 text-left transition-colors"
                style={{
                  backgroundColor: active ? "var(--island-surface-active)" : "transparent",
                }}
              >
                <div className="flex min-w-0 items-center gap-2.5">
                  <AppWindow className="h-3.5 w-3.5 shrink-0 text-[var(--island-text-secondary)]" />
                  <span className="truncate text-[12px] font-medium text-[var(--island-text-primary)]">
                    {row.app.name}
                  </span>
                </div>
                <span className="text-[10px] text-[var(--island-text-muted)]">App</span>
              </button>
            );
          })
        )}
      </div>
    </div>
  );
}
