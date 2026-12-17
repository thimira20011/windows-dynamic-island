import {
  ClipboardPaste,
  Code2,
  Download,
  Eye,
  Image as ImageIcon,
  Inbox,
  Link2,
  Loader2,
  Pin,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { isTauriRuntime, readClipboardImageBytes } from "../lib/bridge";
import type { ClipboardItem } from "../types";

interface ClipboardTabProps {
  items: ClipboardItem[];
  onPaste: (text: string) => void;
  onPasteImage: (id: number) => void;
  onSaveImage: (id: number) => void;
  onSendImageToShelf: (id: number) => void;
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
  onSaveImage,
  onSendImageToShelf,
  onTogglePin,
  onDelete,
  onClearUnpinned,
}: ClipboardTabProps) {
  const [query, setQuery] = useState("");
  const [previewItem, setPreviewItem] = useState<ClipboardItem | null>(null);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);

  // Lazy binary PNG preview: fetches raw ArrayBuffer ONLY on click and revokes Blob URL on close.
  useEffect(() => {
    if (!previewItem) {
      setPreviewUrl(null);
      setPreviewError(null);
      setLoadingPreview(false);
      return;
    }

    if (!isTauriRuntime()) {
      setPreviewUrl(previewItem.imageDataUrl ?? null);
      return;
    }

    let cancelled = false;
    let ownedBlobUrl: string | null = null;
    setLoadingPreview(true);
    setPreviewError(null);
    setPreviewUrl(null);

    void readClipboardImageBytes(previewItem.id)
      .then((buf) => {
        if (cancelled) return;
        const blob = new Blob([buf], { type: "image/png" });
        ownedBlobUrl = URL.createObjectURL(blob);
        setPreviewUrl(ownedBlobUrl);
      })
      .catch((err) => {
        if (!cancelled) {
          setPreviewError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoadingPreview(false);
      });

    return () => {
      cancelled = true;
      if (ownedBlobUrl) {
        URL.revokeObjectURL(ownedBlobUrl);
      }
    };
  }, [previewItem]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter((item) => item.contentText.toLowerCase().includes(q));
  }, [items, query]);

  return (
    <div className="tab-enter relative flex h-[264px] flex-col gap-2">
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
                  {item.kind === "image" && (
                    <button
                      type="button"
                      onClick={() => setPreviewItem(item)}
                      className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-muted)] transition-all hover:bg-[var(--island-surface-active)] hover:text-[var(--island-accent-sky)]"
                      title="Preview full-size image"
                      aria-label="Preview clipboard image"
                    >
                      <Eye className="h-3.5 w-3.5" strokeWidth={1.85} />
                    </button>
                  )}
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

      {/* On-Demand Full-Resolution Image Lightbox (Blob URL revoked immediately on close) */}
      {previewItem && (
        <div
          className="tab-enter absolute inset-0 z-30 flex flex-col justify-between gap-2 rounded-[15px] p-2.5 shadow-2xl"
          style={{
            backgroundColor: "var(--island-popover)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="truncate text-[11.5px] font-semibold text-[var(--island-text-primary)]">
              {previewItem.contentText}
            </span>
            <button
              type="button"
              onClick={() => setPreviewItem(null)}
              className="island-focus-ring flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
              aria-label="Close image preview"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>

          <div
            className="flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-[10px] p-1"
            style={{
              backgroundColor: "var(--island-trough)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            {loadingPreview ? (
              <Loader2 className="h-5 w-5 animate-spin text-[var(--island-text-muted)]" />
            ) : previewError ? (
              <span className="px-3 text-center text-[11px] text-[var(--island-danger)]">
                {previewError}
              </span>
            ) : previewUrl ? (
              <img
                src={previewUrl}
                alt={previewItem.contentText}
                className="max-h-full max-w-full rounded-[6px] object-contain"
                draggable={false}
              />
            ) : null}
          </div>

          <div className="flex items-center justify-end gap-1.5">
            <button
              type="button"
              onClick={() => {
                onPasteImage(previewItem.id);
                setPreviewItem(null);
              }}
              className="island-focus-ring inline-flex h-7 cursor-pointer items-center gap-1 rounded-[9px] px-2.5 text-[11px] font-semibold transition-opacity hover:opacity-90"
              style={{
                backgroundColor: "var(--island-play-bg)",
                color: "var(--island-play-fg)",
              }}
            >
              <ClipboardPaste className="h-3 w-3" />
              Paste
            </button>
            <button
              type="button"
              onClick={() => onSaveImage(previewItem.id)}
              className="island-focus-ring inline-flex h-7 cursor-pointer items-center gap-1 rounded-[9px] px-2.5 text-[11px] font-semibold text-[var(--island-text-primary)] hover:bg-[var(--island-surface-hover)]"
              style={{
                backgroundColor: "var(--island-surface-active)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <Download className="h-3 w-3" />
              Save PNG
            </button>
            <button
              type="button"
              onClick={() => {
                onSendImageToShelf(previewItem.id);
                setPreviewItem(null);
              }}
              className="island-focus-ring inline-flex h-7 cursor-pointer items-center gap-1 rounded-[9px] px-2.5 text-[11px] font-semibold text-[var(--island-text-primary)] hover:bg-[var(--island-surface-hover)]"
              style={{
                backgroundColor: "var(--island-surface-active)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <Inbox className="h-3 w-3" />
              To Shelf
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
