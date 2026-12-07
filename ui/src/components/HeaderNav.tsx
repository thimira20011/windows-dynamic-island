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
  onSelectTab,
  onTogglePin,
}: HeaderNavProps) {
  return (
    <header className="flex items-center justify-between gap-2 pb-3">
      <nav className="flex items-center gap-1" aria-label="Island sections">
        {NAV_ITEMS.map(({ id, label, Icon }) => {
          const isActive = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelectTab(id)}
              title={label}
              className="flex h-8 cursor-pointer items-center gap-1.5 rounded-full transition-colors duration-150"
              style={{
                paddingInline: isActive ? "12px" : "8px",
                backgroundColor: isActive ? "var(--island-surface-active)" : "transparent",
                color: isActive
                  ? "var(--island-text-primary)"
                  : "var(--island-text-secondary)",
              }}
            >
              <Icon className="h-[15px] w-[15px] shrink-0" strokeWidth={1.75} />
              {isActive && (
                <span className="text-[12px] font-semibold tracking-[-0.01em]">{label}</span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Right utility cluster: Pin + Settings (Voice-to-Text intentionally omitted) */}
      <div className="flex items-center gap-1.5">
        <button
          type="button"
          onClick={onTogglePin}
          title={pinned ? "Unpin island" : "Pin island open"}
          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full transition-colors duration-150"
          style={{
            backgroundColor: pinned ? "var(--island-surface-active)" : "transparent",
            color: pinned ? "var(--island-text-primary)" : "var(--island-text-secondary)",
          }}
        >
          <Pin
            className="h-[15px] w-[15px] transition-transform duration-150"
            style={{ transform: pinned ? "rotate(45deg)" : "none" }}
            strokeWidth={1.75}
          />
        </button>

        <button
          type="button"
          onClick={() => onSelectTab(activeTab === "settings" ? "home" : "settings")}
          title="Settings"
          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full transition-colors duration-150"
          style={{
            backgroundColor:
              activeTab === "settings" ? "var(--island-surface-active)" : "transparent",
            color:
              activeTab === "settings"
                ? "var(--island-text-primary)"
                : "var(--island-text-secondary)",
          }}
        >
          <Settings2 className="h-[15px] w-[15px]" strokeWidth={1.75} />
        </button>
      </div>
    </header>
  );
}
