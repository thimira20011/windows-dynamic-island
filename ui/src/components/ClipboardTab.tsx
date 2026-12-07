import { Pin, Search, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import type { ClipboardItem } from "../types";

interface ClipboardTabProps {
  items: ClipboardItem[];
  onPaste: (text: string) => void;
  onTogglePin: (id: number) => void;
  onDelete: (id: number) => void;
  onClearUnpinned: () => void;
}

function formatAge(tsMs: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return "now";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h`;
  return `${Math.floor(diffSec / 86400)}d`;
}

export function ClipboardTab({
  items,
  onPaste,
  onTogglePin,
  onDelete,
  onClearUnpinned,
}: ClipboardTabProps) {
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter((item) => item.contentText.toLowerCase().includes(q));
  }, [items, query]);

  return (
    <div className="flex h-[256px] flex-col gap-2">
      <div className="flex items-center gap-2">
        <div
          className="flex h-8 flex-1 items-center gap-2 rounded-[10px] px-2.5"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          <Search className="h-3.5 w-3.5 text-[var(--island-text-muted)]" strokeWidth={1.8} />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter clipboard history… (click any entry to paste directly)"
            className="w-full bg-transparent text-[12px] text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none"
          />
        </div>

        <button
          type="button"
          onClick={onClearUnpinned}
          className="flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-[10px] px-2.5 text-[11.5px] font-medium text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
          title="Clear unpinned clipboard items"
        >
          <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
          Clear
        </button>
      </div>

      <div className="island-scroll flex flex-1 flex-col gap-1.5 overflow-y-auto pr-1">
        {filtered.length === 0 ? (
          <div
            className="flex flex-1 items-center justify-center rounded-[14px] text-[12px] text-[var(--island-text-muted)]"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            {items.length === 0
              ? "Copy text anywhere on Windows — it appears here instantly."
              : "No matching clipboard entries."}
          </div>
        ) : (
          filtered.map((item) => (
            <div
              key={item.id}
              className="group flex items-center justify-between gap-2 rounded-[11px] px-3 py-2 transition-colors hover:bg-[var(--island-surface-hover)]"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <button
                type="button"
                onClick={() => onPaste(item.contentText)}
                className="min-w-0 flex-1 cursor-pointer text-left"
                title="Click to paste directly into your active window"
              >
                <div className="line-clamp-2 text-[12px] leading-snug text-[var(--island-text-primary)]">
                  {item.contentText}
                </div>
              </button>

              <div className="flex shrink-0 items-center gap-1">
                <span className="font-mono-tabular pr-1 text-[10.5px] text-[var(--island-text-muted)]">
                  {formatAge(item.createdAt)}
                </span>
                <button
                  type="button"
                  onClick={() => onTogglePin(item.id)}
                  className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-[var(--island-surface-active)]"
                  style={{
                    color: item.pinned
                      ? "var(--island-warn)"
                      : "var(--island-text-muted)",
                  }}
                  title={item.pinned ? "Unpin" : "Pin"}
                >
                  <Pin className="h-3.5 w-3.5" strokeWidth={1.85} />
                </button>
                <button
                  type="button"
                  onClick={() => onDelete(item.id)}
                  className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-muted)] opacity-65 transition-colors hover:bg-[var(--island-surface-active)] hover:text-[var(--island-danger)] hover:opacity-100"
                  title="Delete"
                >
                  <Trash2 className="h-3.5 w-3.5" strokeWidth={1.85} />
                </button>
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
