import { Code2, Image as ImageIcon, Link2, Pin, Search, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import type { ClipboardItem } from "../types";

interface ClipboardTabProps {
  items: ClipboardItem[];
  onPaste: (text: string) => void;
  onPasteImage: (id: number) => void;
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

function detectSnippetTag(text: string): "url" | "code" | null {
  const t = text.trim();
  if (/^https?:\/\/\S+$/i.test(t)) return "url";
  if (
    t.includes("=>") ||
    t.includes("cargo ") ||
    t.includes("npm ") ||
    t.includes("git ") ||
    (t.startsWith("{") && t.endsWith("}"))
  ) {
    return "code";
  }
  return null;
}

export function ClipboardTab({
  items,
  onPaste,
  onPasteImage,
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
    <div className="tab-enter flex h-[264px] flex-col gap-2">
      <div className="flex items-center gap-2">
        <div
          className="flex h-8 flex-1 items-center gap-2 rounded-[11px] px-2.5"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          <Search className="h-3.5 w-3.5 text-[var(--island-text-muted)]" strokeWidth={1.8} />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search history… click any card to paste directly"
            className="w-full bg-transparent text-[12px] text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none"
          />
          {items.length > 0 && (
            <span className="font-mono-tabular shrink-0 text-[10.5px] text-[var(--island-text-muted)]">
              {filtered.length}
            </span>
          )}
        </div>

        <button
          type="button"
          onClick={onClearUnpinned}
          className="flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-[11px] px-2.5 text-[11.5px] font-medium text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] active:scale-95"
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
            className="flex flex-1 items-center justify-center rounded-[15px] text-[12px] text-[var(--island-text-muted)]"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            {items.length === 0
              ? "Copy text or screenshots anywhere on Windows — they appear here automatically."
              : "No matching clipboard entries."}
          </div>
        ) : (
          filtered.map((item) => {
            const tag = detectSnippetTag(item.contentText);
            return (
              <div
                key={item.id}
                className="group relative flex items-center justify-between gap-2 overflow-hidden rounded-[12px] px-3 py-2 transition-colors hover:bg-[var(--island-surface-hover)]"
                style={{
                  backgroundColor: "var(--island-surface)",
                  border: "1px solid var(--island-hairline)",
                }}
              >
                {item.pinned && (
                  <span
                    className="absolute top-1.5 bottom-1.5 left-0 w-[2.5px] rounded-r-full"
                    style={{ backgroundColor: "var(--island-warn)" }}
                  />
                )}

                <button
                  type="button"
                  onClick={() =>
                    item.kind === "image" ? onPasteImage(item.id) : onPaste(item.contentText)
                  }
                  className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 text-left"
                  title="Click to paste straight into your active window"
                >
                  {item.kind === "image" && item.imageDataUrl ? (
                    <>
                      <img
                        src={item.imageDataUrl}
                        alt={item.contentText}
                        className="h-11 w-[74px] shrink-0 rounded-[8px] object-cover"
                        style={{
                          border: "1px solid var(--island-hairline)",
                          backgroundColor: "var(--island-trough)",
                        }}
                        draggable={false}
                      />
                      <div className="min-w-0 flex-1">
                        <div
                          className="inline-flex items-center gap-1 rounded px-1.5 py-[1px] text-[10.5px] font-bold uppercase"
                          style={{
                            backgroundColor: "var(--island-badge-ok-bg)",
                            color: "var(--island-badge-ok-fg)",
                          }}
                        >
                          <ImageIcon className="h-2.5 w-2.5" />
                          Image
                        </div>
                        <div className="mt-0.5 truncate text-[11.5px] font-medium text-[var(--island-text-primary)]">
                          {item.contentText}
                        </div>
                      </div>
                    </>
                  ) : (
                    <>
                      {tag === "url" && (
                        <Link2
                          className="h-3.5 w-3.5 shrink-0"
                          style={{ color: "var(--island-accent-sky)" }}
                          strokeWidth={1.85}
                        />
                      )}
                      {tag === "code" && (
                        <Code2
                          className="h-3.5 w-3.5 shrink-0"
                          style={{ color: "var(--island-accent-violet)" }}
                          strokeWidth={1.85}
                        />
                      )}
                      <div
                        className={`line-clamp-2 min-w-0 break-words text-[12px] leading-snug text-[var(--island-text-primary)] ${
                          tag === "code" ? "font-mono-tabular text-[11.5px]" : ""
                        }`}
                      >
                        {item.contentText}
                      </div>
                    </>
                  )}
                </button>

                <div className="flex shrink-0 items-center gap-1">
                  <span className="font-mono-tabular pr-1 text-[10.5px] text-[var(--island-text-muted)]">
                    {formatAge(item.createdAt)}
                  </span>
                  <button
                    type="button"
                    onClick={() => onTogglePin(item.id)}
                    className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-all hover:bg-[var(--island-surface-active)]"
                    style={{
                      color: item.pinned
                        ? "var(--island-warn)"
                        : "var(--island-text-muted)",
                    }}
                    title={item.pinned ? "Unpin" : "Pin"}
                    aria-label={item.pinned ? "Unpin clipboard entry" : "Pin clipboard entry"}
                  >
                    <Pin className="h-3.5 w-3.5" strokeWidth={1.85} />
                  </button>
                  <button
                    type="button"
                    onClick={() => onDelete(item.id)}
                    className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-muted)] opacity-65 transition-all hover:bg-[var(--island-surface-active)] hover:text-[var(--island-danger)] hover:opacity-100"
                    title="Delete"
                    aria-label="Delete clipboard entry"
                  >
                    <Trash2 className="h-3.5 w-3.5" strokeWidth={1.85} />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
