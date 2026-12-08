import {
  ClipboardList,
  CloudSun,
  Home,
  Inbox,
  MessageCircle,
  NotebookPen,
  Pin,
  Settings2,
  SlidersHorizontal,
  Type,
} from "lucide-react";
import type { TabId } from "../types";

interface HeaderNavProps {
  activeTab: TabId;
  pinned: boolean;
  clipboardCount: number;
  shelfCount: number;
  timerActive: boolean;
  updateAvailable: boolean;
  onSelectTab: (tab: TabId) => void;
  onTogglePin: () => void;
}

const NAV_ITEMS: ReadonlyArray<{
  id: Exclude<TabId, "settings">;
  label: string;
  Icon: typeof Home;
}> = [
  { id: "home", label: "Home", Icon: Home },
  { id: "clipboard", label: "Clipboard", Icon: ClipboardList },
  { id: "shelf", label: "Shelf", Icon: Inbox },
  { id: "textTools", label: "Text", Icon: Type },
  { id: "aiChat", label: "AI", Icon: MessageCircle },
  { id: "note", label: "Note", Icon: NotebookPen },
  { id: "weather", label: "Weather", Icon: CloudSun },
  { id: "toggles", label: "Toggles", Icon: SlidersHorizontal },
];

export function HeaderNav({
  activeTab,
  pinned,
  clipboardCount,
  shelfCount,
  timerActive,
  updateAvailable,
  onSelectTab,
  onTogglePin,
}: HeaderNavProps) {
  return (
    <header className="flex items-center justify-between gap-2 pb-2.5">
      <nav className="flex items-center gap-1" aria-label="Island sections">
        {NAV_ITEMS.map(({ id, label, Icon }) => {
          const isActive = activeTab === id;
          const badgeColor =
            !isActive && id === "clipboard" && clipboardCount > 0
              ? "var(--island-accent-dynamic)"
              : !isActive && id === "shelf" && shelfCount > 0
                ? "#38bdf8"
                : !isActive && id === "note" && timerActive
                  ? "var(--island-warn)"
                  : null;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelectTab(id)}
              title={label}
              className="relative flex h-8 cursor-pointer items-center gap-1.5 rounded-full transition-all duration-200 hover:bg-[var(--island-surface-hover)] active:scale-95"
              style={{
                paddingInline: isActive ? "12px" : "9px",
                backgroundColor: isActive ? "var(--island-surface-active)" : undefined,
                color: isActive
                  ? "var(--island-text-primary)"
                  : "var(--island-text-secondary)",
                boxShadow: isActive ? "inset 0 1px 0 var(--island-shell-specular)" : "none",
              }}
            >
              <Icon className="h-[15px] w-[15px] shrink-0" strokeWidth={1.8} />
              {isActive && (
                <span className="text-[12px] font-semibold tracking-[-0.01em]">{label}</span>
              )}
              {badgeColor && (
                <span
                  className="absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full"
                  style={{ backgroundColor: badgeColor }}
                />
              )}
            </button>
          );
        })}
      </nav>

      {/* Right utility cluster: Pin + Settings (Voice-to-Text intentionally omitted) */}
      <div className="flex items-center gap-1">
        <span
          className="mr-1 h-4 w-[1px]"
          style={{ backgroundColor: "var(--island-hairline)" }}
          aria-hidden="true"
        />
        <button
          type="button"
          onClick={onTogglePin}
          title={pinned ? "Unpin island" : "Pin island open"}
          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full transition-all duration-200 hover:bg-[var(--island-surface-hover)] active:scale-90"
          style={{
            backgroundColor: pinned ? "var(--island-surface-active)" : undefined,
            color: pinned ? "var(--island-text-primary)" : "var(--island-text-secondary)",
          }}
        >
          <Pin
            className="h-[15px] w-[15px] transition-transform duration-200"
            style={{ transform: pinned ? "rotate(45deg)" : "none" }}
            strokeWidth={1.8}
          />
        </button>

        <button
          type="button"
          onClick={() => onSelectTab(activeTab === "settings" ? "home" : "settings")}
          title={updateAvailable ? "Settings (Update available!)" : "Settings"}
          className="relative flex h-8 w-8 cursor-pointer items-center justify-center rounded-full transition-all duration-200 hover:bg-[var(--island-surface-hover)] active:scale-90"
          style={{
            backgroundColor:
              activeTab === "settings" ? "var(--island-surface-active)" : undefined,
            color:
              activeTab === "settings"
                ? "var(--island-text-primary)"
                : "var(--island-text-secondary)",
          }}
        >
          <Settings2 className="h-[15px] w-[15px]" strokeWidth={1.8} />
          {updateAvailable && activeTab !== "settings" && (
            <span
              className="absolute top-1.5 right-1.5 h-2 w-2 animate-pulse rounded-full"
              style={{
                backgroundColor: "var(--island-ok)",
                boxShadow: "0 0 8px var(--island-ok)",
              }}
            />
          )}
        </button>
      </div>
    </header>
  );
}
