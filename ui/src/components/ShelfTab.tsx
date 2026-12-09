import {
  Copy,
  File as FileIcon,
  Folder,
  FolderOpen,
  GripVertical,
  Inbox,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { useRef } from "react";
import type { ShelfItem } from "../types";

interface ShelfTabProps {
  items: ShelfItem[];
  dragHover: boolean;
  onPickFiles: () => void;
  onStartDrag: (id: number) => void;
  onReveal: (id: number) => void;
  onCopyPath: (path: string) => void;
  onRemove: (id: number) => void;
  onClear: () => void;
}

function formatFileSize(bytes: number, isDir: boolean): string {
  if (isDir) return "Folder";
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${bytes} B`;
}

function badgeTint(ext: string, isDir: boolean): { bg: string; fg: string } {
  if (isDir) {
    return {
      bg: "var(--island-badge-warn-bg)",
      fg: "var(--island-accent-amber)",
    };
  }
  switch (ext) {
    case "PDF":
      return {
        bg: "var(--island-badge-danger-bg)",
        fg: "var(--island-accent-rose)",
      };
    case "PNG":
    case "JPG":
    case "JPEG":
    case "WEBP":
    case "SVG":
    case "GIF":
      return {
        bg: "var(--island-badge-info-bg)",
        fg: "var(--island-accent-sky)",
      };
    case "ZIP":
    case "RAR":
    case "7Z":
    case "TAR":
      return {
        bg: "color-mix(in srgb, var(--island-accent-violet) 16%, transparent)",
        fg: "var(--island-accent-violet)",
      };
    case "MP4":
    case "MKV":
    case "MP3":
    case "WAV":
      return {
        bg: "color-mix(in srgb, var(--island-accent-pink) 16%, transparent)",
        fg: "var(--island-accent-pink)",
      };
    default:
      return {
        bg: "var(--island-badge-ok-bg)",
        fg: "var(--island-accent-emerald)",
      };
  }
}

export function ShelfTab({
  items,
  dragHover,
  onPickFiles,
  onStartDrag,
  onReveal,
  onCopyPath,
  onRemove,
  onClear,
}: ShelfTabProps) {
  const dragOriginRef = useRef<{ id: number; x: number; y: number; fired: boolean } | null>(null);

  return (
    <div className="tab-enter flex h-[264px] flex-col gap-2">
      {/* Top Action Strip */}
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span className="text-[11.5px] font-semibold text-[var(--island-text-primary)]">
            File Shelf
          </span>
          <span
            className="font-mono-tabular rounded-full px-2 py-0.5 text-[10px] font-semibold text-[var(--island-text-secondary)]"
            style={{ backgroundColor: "var(--island-surface-active)" }}
          >
            {items.length} staged
          </span>
          <span className="hidden text-[11px] text-[var(--island-text-muted)] sm:inline">
            · Drag any card out into another app
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onPickFiles}
            className="flex h-7 cursor-pointer items-center gap-1.5 rounded-[9px] px-2.5 text-[11.5px] font-medium text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)] active:scale-95"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            <Plus className="h-3.5 w-3.5" strokeWidth={2} />
            Add Files
          </button>

          {items.length > 0 && (
            <button
              type="button"
              onClick={onClear}
              className="flex h-7 cursor-pointer items-center gap-1 rounded-[9px] px-2 text-[11px] font-medium text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-danger)]"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
              title="Clear all staged files (never deletes files on disk)"
            >
              <Trash2 className="h-3 w-3" strokeWidth={1.85} />
              Clear
            </button>
          )}
        </div>
      </div>

      {/* Main Drop Zone & Staged File Cards */}
      <div
        className="island-scroll relative flex flex-1 flex-col overflow-y-auto rounded-[16px] p-2.5 transition-all duration-150"
        style={{
          backgroundColor: dragHover
            ? "color-mix(in srgb, var(--island-accent-dynamic) 12%, var(--island-surface))"
            : "var(--island-surface)",
          border: dragHover
            ? "1.5px dashed var(--island-accent-dynamic)"
            : "1px solid var(--island-hairline)",
        }}
      >
        {items.length === 0 ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center">
            <span
              className="flex h-10 w-10 items-center justify-center rounded-[13px]"
              style={{
                backgroundColor: dragHover
                  ? "color-mix(in srgb, var(--island-accent-dynamic) 22%, transparent)"
                  : "var(--island-surface-active)",
                color: dragHover
                  ? "var(--island-accent-dynamic)"
                  : "var(--island-text-secondary)",
              }}
            >
              <Inbox className="h-5 w-5" strokeWidth={1.75} />
            </span>
            <div className="text-[12.5px] font-semibold text-[var(--island-text-primary)]">
              {dragHover ? "Release to stage on shelf" : "Drop files onto the top notch"}
            </div>
            <div className="max-w-[340px] text-[11px] text-[var(--island-text-muted)]">
              Drag files from Explorer here to hold them temporarily, then drag them straight out
              into browsers, chat apps, or folders.
            </div>
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-2">
            {items.map((item) => {
              const tint = badgeTint(item.extension, item.isDir);
              return (
                <div
                  key={item.id}
                  onPointerDown={(e) => {
                    // Only initiate native OLE drag on primary button drags away from action buttons.
                    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
                    dragOriginRef.current = {
                      id: item.id,
                      x: e.clientX,
                      y: e.clientY,
                      fired: false,
                    };
                  }}
                  onPointerMove={(e) => {
                    const origin = dragOriginRef.current;
                    if (!origin || origin.id !== item.id || origin.fired) return;
                    const dist = Math.hypot(e.clientX - origin.x, e.clientY - origin.y);
                    if (dist >= 6) {
                      origin.fired = true;
                      onStartDrag(item.id);
                    }
                  }}
                  onPointerUp={() => {
                    dragOriginRef.current = null;
                  }}
                  onPointerLeave={() => {
                    dragOriginRef.current = null;
                  }}
                  className="group flex min-w-0 cursor-grab items-center gap-2 rounded-[12px] px-2.5 py-2 transition-colors hover:bg-[var(--island-surface-hover)] active:cursor-grabbing"
                  style={{
                    backgroundColor: "var(--island-card-subtle)",
                    border: "1px solid var(--island-hairline)",
                  }}
                  title={`Drag out to another app · ${item.filePath}`}
                >
                  <GripVertical
                    className="h-3.5 w-3.5 shrink-0 text-[var(--island-text-muted)] opacity-60 group-hover:opacity-100"
                    strokeWidth={1.8}
                  />

                  <span
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px]"
                    style={{ backgroundColor: tint.bg, color: tint.fg }}
                  >
                    {item.isDir ? (
                      <Folder className="h-4 w-4" strokeWidth={1.85} />
                    ) : item.extension ? (
                      <span className="font-mono-tabular text-[10px] font-bold">
                        {item.extension.slice(0, 4)}
                      </span>
                    ) : (
                      <FileIcon className="h-4 w-4" strokeWidth={1.85} />
                    )}
                  </span>

                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[12px] font-semibold text-[var(--island-text-primary)]">
                      {item.displayName}
                    </div>
                    <div className="font-mono-tabular truncate text-[10.5px] text-[var(--island-text-muted)]">
                      {formatFileSize(item.sizeBytes, item.isDir)}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-0.5 opacity-80 group-hover:opacity-100">
                    <button
                      type="button"
                      onClick={() => onReveal(item.id)}
                      className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-active)] hover:text-[var(--island-text-primary)]"
                      title="Reveal in Explorer"
                      aria-label={`Reveal ${item.displayName} in Explorer`}
                    >
                      <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.8} />
                    </button>
                    <button
                      type="button"
                      onClick={() => onCopyPath(item.filePath)}
                      className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-active)] hover:text-[var(--island-text-primary)]"
                      title="Copy full path"
                      aria-label={`Copy path for ${item.displayName}`}
                    >
                      <Copy className="h-3 w-3" strokeWidth={1.8} />
                    </button>
                    <button
                      type="button"
                      onClick={() => onRemove(item.id)}
                      className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-muted)] hover:bg-[var(--island-surface-active)] hover:text-[var(--island-danger)]"
                      title="Remove from shelf"
                      aria-label={`Remove ${item.displayName} from shelf`}
                    >
                      <X className="h-3.5 w-3.5" strokeWidth={1.9} />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
