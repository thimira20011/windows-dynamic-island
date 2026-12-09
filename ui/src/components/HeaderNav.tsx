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
import { memo, useRef } from "react";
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

export const HeaderNav = memo(function HeaderNav({
  activeTab,
  pinned,
  clipboardCount,
  shelfCount,
  timerActive,
  updateAvailable,
  onSelectTab,
  onTogglePin,
}: HeaderNavProps) {
  const tabRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const handleTabKeyDown = (e: React.KeyboardEvent, idx: number) => {
    let nextIdx: number | null = null;
    if (e.key === "ArrowRight") nextIdx = (idx + 1) % NAV_ITEMS.length;
    else if (e.key === "ArrowLeft") nextIdx = (idx - 1 + NAV_ITEMS.length) % NAV_ITEMS.length;
    else if (e.key === "Home") nextIdx = 0;
    else if (e.key === "End") nextIdx = NAV_ITEMS.length - 1;
    if (nextIdx !== null) {
      e.preventDefault();
      onSelectTab(NAV_ITEMS[nextIdx].id);
      tabRefs.current[nextIdx]?.focus();
    }
  };

  return (
    <header className="flex items-center justify-between gap-2 pb-2.5">
      <nav
        role="tablist"
        aria-label="Island sections"
        className="flex items-center gap-1"
      >
        {NAV_ITEMS.map(({ id, label, Icon }, idx) => {
          const isActive = activeTab === id;
          const badgeColor =
            !isActive && id === "clipboard" && clipboardCount > 0
              ? "var(--island-accent-dynamic)"
              : !isActive && id === "shelf" && shelfCount > 0
                ? "var(--island-accent-sky)"
                : !isActive && id === "note" && timerActive
                  ? "var(--island-warn)"
                  : null;
          return (
            <button
              key={id}
              ref={(el) => {
                tabRefs.current[idx] = el;
              }}
              type="button"
              role="tab"
              aria-selected={isActive}
              aria-label={label}
              tabIndex={isActive || (activeTab === "settings" && idx === 0) ? 0 : -1}
              onClick={() => onSelectTab(id)}
              onKeyDown={(e) => handleTabKeyDown(e, idx)}
              title={label}
              className="island-focus-ring relative flex h-8 cursor-pointer items-center gap-1.5 rounded-full transition-colors duration-150 hover:bg-[var(--island-surface-hover)] active:scale-95"
              style={{
                paddingInline: isActive ? "12px" : "9px",
                backgroundColor: isActive ? "var(--island-surface-active)" : undefined,
                color: isActive
                  ? "var(--island-text-primary)"
                  : "var(--island-text-secondary)",
                boxShadow: isActive ? "inset 0 1px 0 var(--island-inset-rim)" : "none",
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

      {/* Right utility cluster: Pin + Settings */}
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
          aria-label={pinned ? "Unpin island" : "Pin island open"}
          aria-pressed={pinned}
          className="island-focus-ring flex h-8 w-8 cursor-pointer items-center justify-center rounded-full transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-90"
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
          aria-label={updateAvailable ? "Settings, update available" : "Settings"}
          aria-pressed={activeTab === "settings"}
          className="island-focus-ring relative flex h-8 w-8 cursor-pointer items-center justify-center rounded-full transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-90"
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
});
