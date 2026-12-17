import {
  Bell,
  Bold,
  Check,
  CheckSquare,
  Copy,
  Flag,
  Highlighter,
  Italic,
  List,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Strikethrough,
  Trash2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { copyPlainText } from "../lib/bridge";
import type {
  NoteFolder,
  NoteItem,
  ReminderItem,
  StopwatchState,
  TimerSnapshot,
} from "../types";

interface NoteTabProps {
  folders: NoteFolder[];
  activeNote: NoteItem | null;
  reminders: ReminderItem[];
  timer: TimerSnapshot;
  stopwatch: StopwatchState;
  clockMode: "timer" | "stopwatch";
  onClockModeChange: (mode: "timer" | "stopwatch") => void;
  onStopwatchToggle: () => void;
  onStopwatchLap: () => void;
  onStopwatchReset: () => void;
  onSelectFolder: (folderId: number) => void;
  onCreateFolder: (name: string) => void;
  onDeleteFolder: (folderId: number) => void;
  onSaveNote: (id: number, title: string, content: string) => void;
  onTimerStart: () => void;
  onTimerPause: () => void;
  onTimerAddMinute: (minutes: number) => void;
  onTimerReset: () => void;
  onTimerSetPreset: (minutes: number) => void;
  onCreateReminder: (input: string) => Promise<boolean>;
  onToggleReminder: (id: number, completed: boolean) => void;
  onSnoozeReminder: (id: number, minutes: number) => void;
  onDeleteReminder: (id: number) => void;
  onNotice: (msg: string) => void;
}

const PRESET_MINUTES = [5, 15, 25, 45] as const;

function formatTimerClock(secs: number): string {
  const safe = Math.max(0, Math.floor(secs));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatStopwatchMs(ms: number): string {
  const safe = Math.max(0, Math.floor(ms));
  const mins = Math.floor(safe / 60_000);
  const secs = Math.floor((safe % 60_000) / 1000);
  const tenths = Math.floor((safe % 1000) / 100);
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}.${tenths}`;
}

function formatDueLabel(dueAtSecs: number): { label: string; overdue: boolean } {
  const nowSecs = Math.floor(Date.now() / 1000);
  const diff = dueAtSecs - nowSecs;
  if (diff <= 0) {
    return { label: "Due now", overdue: true };
  }
  if (diff < 60) {
    return { label: `in ${diff}s`, overdue: false };
  }
  if (diff < 3600) {
    return { label: `in ${Math.round(diff / 60)} min`, overdue: false };
  }
  const dueDate = new Date(dueAtSecs * 1000);
  const nowDate = new Date();
  const hh = String(dueDate.getHours()).padStart(2, "0");
  const mm = String(dueDate.getMinutes()).padStart(2, "0");
  const sameDay =
    dueDate.getFullYear() === nowDate.getFullYear() &&
    dueDate.getMonth() === nowDate.getMonth() &&
    dueDate.getDate() === nowDate.getDate();
  if (sameDay) {
    return { label: `today ${hh}:${mm}`, overdue: false };
  }
  const tomorrow = new Date(nowDate);
  tomorrow.setDate(nowDate.getDate() + 1);
  const isTmr =
    dueDate.getFullYear() === tomorrow.getFullYear() &&
    dueDate.getMonth() === tomorrow.getMonth() &&
    dueDate.getDate() === tomorrow.getDate();
  if (isTmr) {
    return { label: `tomorrow ${hh}:${mm}`, overdue: false };
  }
  const day = dueDate.toLocaleDateString("en-US", {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
  return { label: `${day} ${hh}:${mm}`, overdue: false };
}

export function NoteTab({
  folders,
  activeNote,
  reminders,
  timer,
  stopwatch,
  clockMode,
  onClockModeChange,
  onStopwatchToggle,
  onStopwatchLap,
  onStopwatchReset,
  onSelectFolder,
  onCreateFolder,
  onDeleteFolder,
  onSaveNote,
  onTimerStart,
  onTimerPause,
  onTimerAddMinute,
  onTimerReset,
  onTimerSetPreset,
  onCreateReminder,
  onToggleReminder,
  onSnoozeReminder,
  onDeleteReminder,
  onNotice,
}: NoteTabProps) {
  const [title, setTitle] = useState(activeNote?.title ?? "");
  const [content, setContent] = useState(activeNote?.content ?? "");
  const [addingFolder, setAddingFolder] = useState(false);
  const [newFolderName, setNewFolderName] = useState("");
  const [reminderInput, setReminderInput] = useState("");
  const [previewMode, setPreviewMode] = useState(false);
  const [swNowMs, setSwNowMs] = useState(() => Date.now());

  // Tick Stopwatch display ONLY while NoteTab is mounted in Stopwatch mode & running (0% idle CPU).
  useEffect(() => {
    if (clockMode !== "stopwatch" || !stopwatch.running) return;
    setSwNowMs(Date.now());
    const id = window.setInterval(() => setSwNowMs(Date.now()), 100);
    return () => window.clearInterval(id);
  }, [clockMode, stopwatch.running]);

  const stopwatchElapsedMs =
    stopwatch.accumulatedMs +
    (stopwatch.running && stopwatch.startedAtMs !== null
      ? Math.max(0, swNowMs - stopwatch.startedAtMs)
      : 0);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const reminderInputRef = useRef<HTMLInputElement | null>(null);
  const saveTimerRef = useRef<number | null>(null);
  const noteIdRef = useRef<number | null>(activeNote?.id ?? null);
  const dirtyNoteRef = useRef<{ id: number; title: string; content: string } | null>(null);
  const onSaveNoteRef = useRef(onSaveNote);
  onSaveNoteRef.current = onSaveNote;

  const flushPendingSave = useCallback(() => {
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    const dirty = dirtyNoteRef.current;
    if (dirty) {
      dirtyNoteRef.current = null;
      onSaveNoteRef.current(dirty.id, dirty.title, dirty.content);
    }
  }, []);

  // Sync editor whenever user switches folders.
  useEffect(() => {
    if (activeNote && activeNote.id !== noteIdRef.current) {
      noteIdRef.current = activeNote.id;
      dirtyNoteRef.current = null;
      setTitle(activeNote.title);
      setContent(activeNote.content);
    } else if (activeNote && noteIdRef.current === null) {
      noteIdRef.current = activeNote.id;
      dirtyNoteRef.current = null;
      setTitle(activeNote.title);
      setContent(activeNote.content);
    }
  }, [activeNote]);

  const scheduleSave = (nextTitle: string, nextContent: string) => {
    if (!activeNote) return;
    const targetId = activeNote.id;
    dirtyNoteRef.current = { id: targetId, title: nextTitle, content: nextContent };
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
    }
    saveTimerRef.current = window.setTimeout(() => {
      saveTimerRef.current = null;
      dirtyNoteRef.current = null;
      onSaveNoteRef.current(targetId, nextTitle, nextContent);
    }, 320);
  };

  // Flush any unsaved edits immediately when NoteTab unmounts (e.g. closing island quickly).
  useEffect(() => {
    return () => {
      flushPendingSave();
    };
  }, [flushPendingSave]);

  const wrapSelection = (before: string, after: string) => {
    const ta = textareaRef.current;
    if (!ta) return;
    const start = ta.selectionStart;
    const end = ta.selectionEnd;
    const selected = content.slice(start, end) || "text";
    const next = `${content.slice(0, start)}${before}${selected}${after}${content.slice(end)}`;
    setContent(next);
    scheduleSave(title, next);
  };

  const insertLinePrefix = (prefix: string) => {
    const ta = textareaRef.current;
    if (!ta) {
      const next = content ? `${content}\n${prefix}` : prefix;
      setContent(next);
      scheduleSave(title, next);
      return;
    }
    const start = ta.selectionStart;
    const lineStart = content.lastIndexOf("\n", start - 1) + 1;
    const next = `${content.slice(0, lineStart)}${prefix}${content.slice(lineStart)}`;
    setContent(next);
    scheduleSave(title, next);
  };

  const toggleChecklistLine = (lineIdx: number) => {
    const lines = content.split("\n");
    const line = lines[lineIdx];
    if (line === undefined) return;
    if (line.startsWith("[x] ") || line.startsWith("[X] ")) {
      lines[lineIdx] = `[ ] ${line.slice(4)}`;
    } else if (line.startsWith("[ ] ")) {
      lines[lineIdx] = `[x] ${line.slice(4)}`;
    }
    const next = lines.join("\n");
    setContent(next);
    scheduleSave(title, next);
  };

  const handleRemindFromNote = () => {
    const ta = textareaRef.current;
    let seed = "";
    if (ta && ta.selectionEnd > ta.selectionStart) {
      seed = content.slice(ta.selectionStart, ta.selectionEnd).trim();
    } else if (title.trim()) {
      seed = title.trim();
    }
    setReminderInput(seed ? `${seed} in 25 min` : "in 25 min");
    reminderInputRef.current?.focus();
  };

  const handleSubmitReminder = async (e: React.FormEvent) => {
    e.preventDefault();
    const text = reminderInput.trim();
    if (!text) return;
    const ok = await onCreateReminder(text);
    if (ok) {
      setReminderInput("");
    }
  };

  // Timer SVG ring geometry
  const ringR = 26;
  const ringCirc = 2 * Math.PI * ringR;
  const progress =
    timer.totalSecs > 0 ? Math.max(0, Math.min(1, timer.remainingSecs / timer.totalSecs)) : 0;
  const dashOffset = ringCirc * (1 - progress);

  const finishCaption = useMemo(() => {
    const totalMins = Math.max(1, Math.round(timer.totalSecs / 60));
    const endDate =
      timer.running && timer.endsAtMs
        ? new Date(timer.endsAtMs)
        : new Date(Date.now() + timer.remainingSecs * 1000);
    const hh = String(endDate.getHours()).padStart(2, "0");
    const mm = String(endDate.getMinutes()).padStart(2, "0");
    return `until ${hh}:${mm} · ${totalMins} min in all`;
  }, [timer.running, timer.endsAtMs, timer.remainingSecs, timer.totalSecs]);

  const activeReminders = reminders.filter((r) => !r.completed);
  const parsedLines = useMemo(() => content.split("\n"), [content]);

  return (
    <div className="tab-enter grid h-[264px] min-w-0 grid-cols-[minmax(0,1.32fr)_minmax(0,1fr)] gap-2.5">
      {/* Left Pane: Multi-Folder Notes & Interactive Checklist Editor */}
      <div className="flex min-w-0 flex-col gap-2">
        {/* Folder Pills Row */}
        <div className="no-scrollbar flex items-center gap-1.5 overflow-x-auto">
          {folders.map((folder) => {
            const isActive = activeNote?.folderId === folder.id;
            return (
              <button
                key={folder.id}
                type="button"
                onClick={() => {
                  flushPendingSave();
                  onSelectFolder(folder.id);
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (folders.length > 1) {
                    flushPendingSave();
                    onDeleteFolder(folder.id);
                  }
                }}
                title={
                  folders.length > 1 ? "Click to open · Right-click to delete folder" : folder.name
                }
                className="island-focus-ring shrink-0 cursor-pointer rounded-full px-3 py-1 text-[11.5px] font-semibold transition-all duration-150"
                style={{
                  backgroundColor: isActive
                    ? "var(--island-surface-active)"
                    : "var(--island-surface)",
                  color: isActive
                    ? "var(--island-text-primary)"
                    : "var(--island-text-secondary)",
                  border: "1px solid var(--island-hairline)",
                }}
              >
                {folder.name}
              </button>
            );
          })}

          {addingFolder ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (newFolderName.trim()) {
                  flushPendingSave();
                  onCreateFolder(newFolderName.trim());
                }
                setNewFolderName("");
                setAddingFolder(false);
              }}
              className="flex items-center gap-1"
            >
              <input
                type="text"
                autoFocus
                value={newFolderName}
                onChange={(e) => setNewFolderName(e.target.value)}
                onBlur={() => {
                  setAddingFolder(false);
                  setNewFolderName("");
                }}
                placeholder="Folder…"
                maxLength={20}
                className="h-6 w-20 rounded-full px-2 text-[11px] text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none select-text"
                style={{
                  backgroundColor: "var(--island-surface)",
                  border: "1px solid var(--island-accent-dynamic)",
                }}
              />
            </form>
          ) : (
            <button
              type="button"
              onClick={() => setAddingFolder(true)}
              className="island-focus-ring flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
              title="New folder"
              aria-label="New note folder"
            >
              <Plus className="h-3.5 w-3.5" strokeWidth={2} />
            </button>
          )}
        </div>

        {/* Editor Card */}
        <div
          className="flex min-h-0 flex-1 flex-col rounded-[16px] p-3"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          <div className="flex items-center justify-between gap-2">
            <input
              type="text"
              value={title}
              onChange={(e) => {
                setTitle(e.target.value);
                scheduleSave(e.target.value, content);
              }}
              placeholder="Note title…"
              className="min-w-0 flex-1 bg-transparent text-[13.5px] font-bold tracking-[-0.015em] text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none select-text"
            />
            <button
              type="button"
              onClick={() => setPreviewMode((p) => !p)}
              className="island-focus-ring shrink-0 cursor-pointer rounded-md px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
            >
              {previewMode ? "Edit" : "Checklist"}
            </button>
          </div>

          {previewMode ? (
            <div className="island-scroll mt-2 flex flex-1 flex-col gap-1.5 overflow-y-auto pr-1 text-[12px]">
              {parsedLines.map((line, idx) => {
                const isChecked = line.startsWith("[x] ") || line.startsWith("[X] ");
                const isUnchecked = line.startsWith("[ ] ");
                if (isChecked || isUnchecked) {
                  return (
                    <button
                      key={idx}
                      type="button"
                      onClick={() => toggleChecklistLine(idx)}
                      className="flex cursor-pointer items-start gap-2 text-left"
                    >
                      <span
                        className="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full transition-colors"
                        style={{
                          backgroundColor: isChecked ? "var(--island-warn)" : "transparent",
                          border: isChecked
                            ? "1px solid var(--island-warn)"
                            : "1.5px solid var(--island-text-muted)",
                          color: "#ffffff",
                        }}
                      >
                        {isChecked && <Check className="h-2.5 w-2.5" strokeWidth={3} />}
                      </span>
                      <span
                        className={
                          isChecked
                            ? "text-[var(--island-text-muted)] line-through"
                            : "text-[var(--island-text-primary)]"
                        }
                      >
                        {renderInlineFormatting(line.slice(4))}
                      </span>
                    </button>
                  );
                }
                return (
                  <div key={idx} className="text-[var(--island-text-primary)]">
                    {line.trim() === "" ? "\u00A0" : renderInlineFormatting(line)}
                  </div>
                );
              })}
            </div>
          ) : (
            <textarea
              ref={textareaRef}
              value={content}
              onChange={(e) => {
                setContent(e.target.value);
                scheduleSave(title, e.target.value);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  const ta = e.currentTarget;
                  const lineStart = content.lastIndexOf("\n", ta.selectionStart - 1) + 1;
                  const currentLine = content.slice(lineStart, ta.selectionStart);
                  if (
                    currentLine.startsWith("[ ] ") ||
                    currentLine.startsWith("[x] ") ||
                    currentLine.startsWith("- ")
                  ) {
                    e.preventDefault();
                    const nextPrefix = currentLine.startsWith("- ") ? "\n- " : "\n[ ] ";
                    const next = `${content.slice(0, ta.selectionStart)}${nextPrefix}${content.slice(ta.selectionEnd)}`;
                    setContent(next);
                    scheduleSave(title, next);
                  }
                }
              }}
              placeholder="Write notes, or prefix lines with [ ] for checklists…"
              className="island-scroll mt-1.5 min-h-0 flex-1 resize-none bg-transparent text-[12px] leading-relaxed text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none select-text"
            />
          )}

          {/* Bottom Formatting & Action Toolbar */}
          <div
            className="mt-2 flex items-center justify-between gap-1 pt-2"
            style={{ borderTop: "1px solid var(--island-hairline)" }}
          >
            <div className="flex items-center gap-0.5">
              <ToolbarBtn title="Bold" onClick={() => wrapSelection("**", "**")}>
                <Bold className="h-3.5 w-3.5" strokeWidth={2.1} />
              </ToolbarBtn>
              <ToolbarBtn title="Italic" onClick={() => wrapSelection("*", "*")}>
                <Italic className="h-3.5 w-3.5" strokeWidth={2} />
              </ToolbarBtn>
              <ToolbarBtn title="Strikethrough" onClick={() => wrapSelection("~~", "~~")}>
                <Strikethrough className="h-3.5 w-3.5" strokeWidth={2} />
              </ToolbarBtn>
              <ToolbarBtn title="Highlight" onClick={() => wrapSelection("==", "==")}>
                <Highlighter className="h-3.5 w-3.5" strokeWidth={1.9} />
              </ToolbarBtn>
              <ToolbarBtn title="Add checklist item" onClick={() => insertLinePrefix("[ ] ")}>
                <CheckSquare className="h-3.5 w-3.5" strokeWidth={1.9} />
              </ToolbarBtn>
              <ToolbarBtn title="Add bullet" onClick={() => insertLinePrefix("- ")}>
                <List className="h-3.5 w-3.5" strokeWidth={1.9} />
              </ToolbarBtn>
            </div>

            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={handleRemindFromNote}
                className="island-focus-ring flex h-6 cursor-pointer items-center gap-1 rounded-md px-1.5 text-[10.5px] font-medium text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
                title="Create reminder from note"
              >
                <Bell className="h-3 w-3" strokeWidth={1.9} />
                Remind
              </button>
              <ToolbarBtn
                title="Copy note text"
                onClick={() => {
                  const full = [title, content].filter(Boolean).join("\n");
                  if (full) {
                    void copyPlainText(full)
                      .then(() => onNotice("Note copied to clipboard"))
                      .catch((err) => onNotice(String(err)));
                  }
                }}
              >
                <Copy className="h-3 w-3" strokeWidth={1.9} />
              </ToolbarBtn>
              <ToolbarBtn
                title="Clear note"
                onClick={() => {
                  setTitle("");
                  setContent("");
                  scheduleSave("", "");
                }}
              >
                <Trash2 className="h-3 w-3" strokeWidth={1.9} />
              </ToolbarBtn>
            </div>
          </div>
        </div>
      </div>

      {/* Right Pane: Circular Pomodoro Timer / Stopwatch + Natural-Language Reminders */}
      <div
        className="flex min-w-0 flex-col justify-between gap-2 rounded-[16px] p-3"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        {/* Timer / Stopwatch Switch + Ring Controls */}
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <div
              className="flex rounded-full p-0.5"
              style={{ backgroundColor: "var(--island-trough)" }}
            >
              {(["timer", "stopwatch"] as const).map((m) => {
                const active = clockMode === m;
                return (
                  <button
                    key={m}
                    type="button"
                    onClick={() => onClockModeChange(m)}
                    className="island-focus-ring cursor-pointer rounded-full px-2 py-0.5 text-[10px] font-semibold transition-colors"
                    style={{
                      backgroundColor: active ? "var(--island-surface-active)" : "transparent",
                      color: active
                        ? "var(--island-text-primary)"
                        : "var(--island-text-secondary)",
                    }}
                  >
                    {m === "timer" ? "Timer" : "Stopwatch"}
                  </button>
                );
              })}
            </div>
            {clockMode === "timer" ? (
              <div className="flex shrink-0 items-center gap-0.5">
                {PRESET_MINUTES.map((m) => (
                  <button
                    key={m}
                    type="button"
                    onClick={() => onTimerSetPreset(m)}
                    className="island-focus-ring font-mono-tabular cursor-pointer rounded px-1 py-0.5 text-[10px] font-semibold transition-colors hover:bg-[var(--island-surface-hover)]"
                    style={{
                      color:
                        Math.round(timer.totalSecs / 60) === m
                          ? "var(--island-warn)"
                          : "var(--island-text-muted)",
                    }}
                  >
                    {m}m
                  </button>
                ))}
              </div>
            ) : (
              <span className="font-mono-tabular text-[10px] text-[var(--island-text-muted)]">
                {stopwatch.laps.length > 0
                  ? `${stopwatch.laps.length} ${stopwatch.laps.length === 1 ? "lap" : "laps"}`
                  : "60s sweep"}
              </span>
            )}
          </div>

          {clockMode === "timer" ? (
            <>
              <div className="flex items-center gap-3">
                <div className="relative flex h-[60px] w-[60px] shrink-0 items-center justify-center">
                  <svg width="60" height="60" viewBox="0 0 62 62" className="-rotate-90">
                    <circle
                      cx="31"
                      cy="31"
                      r={ringR}
                      fill="none"
                      stroke="var(--island-track)"
                      strokeWidth="4.5"
                    />
                    <circle
                      cx="31"
                      cy="31"
                      r={ringR}
                      fill="none"
                      stroke="var(--island-warn)"
                      strokeWidth="4.5"
                      strokeLinecap="round"
                      strokeDasharray={ringCirc}
                      strokeDashoffset={dashOffset}
                      style={{ transition: "stroke-dashoffset 280ms ease-out" }}
                    />
                  </svg>
                  <span className="font-mono-tabular absolute text-[12.5px] font-bold tracking-[-0.03em] text-[var(--island-text-primary)]">
                    {formatTimerClock(timer.remainingSecs)}
                  </span>
                </div>

                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                  <button
                    type="button"
                    onClick={timer.running ? onTimerPause : onTimerStart}
                    className="island-focus-ring flex h-7 w-full cursor-pointer items-center justify-center gap-1.5 rounded-full text-[11.5px] font-semibold transition-all hover:opacity-90 active:scale-[0.97]"
                    style={{
                      backgroundColor: timer.running
                        ? "var(--island-surface-active)"
                        : "var(--island-play-bg)",
                      color: timer.running ? "var(--island-text-primary)" : "var(--island-play-fg)",
                    }}
                  >
                    {timer.running ? (
                      <>
                        <Pause className="h-3 w-3 fill-current" />
                        Pause
                      </>
                    ) : (
                      <>
                        <Play className="h-3 w-3 fill-current" />
                        Start
                      </>
                    )}
                  </button>

                  <div className="grid grid-cols-2 gap-1.5">
                    <button
                      type="button"
                      onClick={() => onTimerAddMinute(1)}
                      className="island-focus-ring h-6 cursor-pointer rounded-full text-[10.5px] font-semibold text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
                      style={{ backgroundColor: "var(--island-surface-active)" }}
                    >
                      +1 min
                    </button>
                    <button
                      type="button"
                      onClick={onTimerReset}
                      className="island-focus-ring flex h-6 cursor-pointer items-center justify-center gap-1 rounded-full text-[10.5px] font-semibold text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
                      style={{ backgroundColor: "var(--island-surface-active)" }}
                    >
                      <RotateCcw className="h-2.5 w-2.5" strokeWidth={2.2} />
                      Reset
                    </button>
                  </div>
                </div>
              </div>

              <span className="font-mono-tabular truncate text-[10px] text-[var(--island-text-muted)]">
                {finishCaption}
              </span>
            </>
          ) : (
            <>
              <div className="flex items-center gap-3">
                <div className="relative flex h-[60px] w-[60px] shrink-0 items-center justify-center">
                  <svg width="60" height="60" viewBox="0 0 62 62" className="-rotate-90">
                    <circle
                      cx="31"
                      cy="31"
                      r={ringR}
                      fill="none"
                      stroke="var(--island-track)"
                      strokeWidth="4.5"
                    />
                    <circle
                      cx="31"
                      cy="31"
                      r={ringR}
                      fill="none"
                      stroke="var(--island-accent-cyan)"
                      strokeWidth="4.5"
                      strokeLinecap="round"
                      strokeDasharray={ringCirc}
                      strokeDashoffset={ringCirc * (1 - ((stopwatchElapsedMs % 60_000) / 60_000))}
                    />
                  </svg>
                  <span className="font-mono-tabular absolute text-[10.5px] font-bold tracking-[-0.04em] text-[var(--island-text-primary)]">
                    {formatStopwatchMs(stopwatchElapsedMs)}
                  </span>
                </div>

                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                  <button
                    type="button"
                    onClick={onStopwatchToggle}
                    className="island-focus-ring flex h-7 w-full cursor-pointer items-center justify-center gap-1.5 rounded-full text-[11.5px] font-semibold transition-all hover:opacity-90 active:scale-[0.97]"
                    style={{
                      backgroundColor: stopwatch.running
                        ? "var(--island-surface-active)"
                        : "var(--island-play-bg)",
                      color: stopwatch.running
                        ? "var(--island-text-primary)"
                        : "var(--island-play-fg)",
                    }}
                  >
                    {stopwatch.running ? (
                      <>
                        <Pause className="h-3 w-3 fill-current" />
                        Pause
                      </>
                    ) : (
                      <>
                        <Play className="h-3 w-3 fill-current" />
                        {stopwatchElapsedMs > 0 ? "Resume" : "Start"}
                      </>
                    )}
                  </button>

                  <div className="grid grid-cols-2 gap-1.5">
                    <button
                      type="button"
                      disabled={stopwatchElapsedMs === 0}
                      onClick={onStopwatchLap}
                      className="island-focus-ring flex h-6 cursor-pointer items-center justify-center gap-1 rounded-full text-[10.5px] font-semibold text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] disabled:opacity-40"
                      style={{ backgroundColor: "var(--island-surface-active)" }}
                    >
                      <Flag className="h-2.5 w-2.5" strokeWidth={2.1} />
                      Lap
                    </button>
                    <button
                      type="button"
                      disabled={stopwatchElapsedMs === 0 && stopwatch.laps.length === 0}
                      onClick={onStopwatchReset}
                      className="island-focus-ring flex h-6 cursor-pointer items-center justify-center gap-1 rounded-full text-[10.5px] font-semibold text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] disabled:opacity-40"
                      style={{ backgroundColor: "var(--island-surface-active)" }}
                    >
                      <RotateCcw className="h-2.5 w-2.5" strokeWidth={2.2} />
                      Reset
                    </button>
                  </div>
                </div>
              </div>

              <div className="no-scrollbar flex items-center gap-1.5 overflow-x-auto text-[10px] text-[var(--island-text-muted)]">
                {stopwatch.laps.length === 0 ? (
                  <span>Press Lap to record split times</span>
                ) : (
                  stopwatch.laps
                    .slice(-4)
                    .reverse()
                    .map((lapMs, i) => {
                      const lapNum = stopwatch.laps.length - i;
                      return (
                        <span
                          key={lapNum}
                          className="font-mono-tabular shrink-0 rounded px-1.5 py-0.5 text-[var(--island-text-secondary)]"
                          style={{ backgroundColor: "var(--island-card-subtle)" }}
                        >
                          #{lapNum} {formatStopwatchMs(lapMs)}
                        </span>
                      );
                    })
                )}
              </div>
            </>
          )}
        </div>

        {/* Reminders Section */}
        <div
          className="flex min-h-0 flex-1 flex-col gap-1.5 pt-2"
          style={{ borderTop: "1px solid var(--island-hairline)" }}
        >
          <div className="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--island-text-primary)]">
            <Bell className="h-3 w-3 text-[var(--island-text-secondary)]" strokeWidth={1.9} />
            <span>Reminders</span>
            <span
              className="font-mono-tabular rounded-full px-1.5 py-[1px] text-[10.5px] text-[var(--island-text-secondary)]"
              style={{ backgroundColor: "var(--island-surface-active)" }}
            >
              {activeReminders.length}
            </span>
          </div>

          <div className="island-scroll flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto pr-0.5">
            {reminders.length === 0 ? (
              <div className="flex flex-1 items-center text-[10.5px] text-[var(--island-text-muted)]">
                Try &ldquo;Call mum tomorrow at 9&rdquo; or &ldquo;Break in 25 min&rdquo;
              </div>
            ) : (
              reminders.map((rem) => {
                const due = formatDueLabel(rem.dueAt);
                return (
                  <div
                    key={rem.id}
                    className="group flex min-w-0 items-center justify-between gap-1.5 rounded-[8px] px-1.5 py-1 hover:bg-[var(--island-surface-hover)]"
                  >
                    <button
                      type="button"
                      onClick={() => onToggleReminder(rem.id, !rem.completed)}
                      className="flex min-w-0 flex-1 cursor-pointer items-start gap-1.5 text-left"
                    >
                      <Bell
                        className="mt-0.5 h-3 w-3 shrink-0"
                        style={{
                          color: rem.completed
                            ? "var(--island-ok)"
                            : due.overdue
                              ? "var(--island-warn)"
                              : "var(--island-text-muted)",
                        }}
                        strokeWidth={1.9}
                      />
                      <div className="min-w-0 flex-1">
                        <div
                          className={`truncate text-[11px] font-medium ${
                            rem.completed
                              ? "text-[var(--island-text-muted)] line-through"
                              : "text-[var(--island-text-primary)]"
                          }`}
                        >
                          {rem.title}
                        </div>
                        <div
                          className="font-mono-tabular text-[10.5px]"
                          style={{
                            color:
                              !rem.completed && due.overdue
                                ? "var(--island-warn)"
                                : "var(--island-text-muted)",
                          }}
                        >
                          {rem.completed ? "Done" : due.label}
                        </div>
                      </div>
                    </button>

                    <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100">
                      {!rem.completed && (
                        <button
                          type="button"
                          onClick={() => onSnoozeReminder(rem.id, 5)}
                          className="font-mono-tabular cursor-pointer rounded px-1 py-0.5 text-[10.5px] font-semibold text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-active)] hover:text-[var(--island-text-primary)]"
                          title="Snooze 5 minutes"
                        >
                          +5m
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => onDeleteReminder(rem.id)}
                        className="flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--island-text-muted)] hover:bg-[var(--island-surface-active)] hover:text-[var(--island-danger)]"
                        title="Delete reminder"
                        aria-label="Delete reminder"
                      >
                        <X className="h-3 w-3" strokeWidth={2} />
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>

          <form onSubmit={(e) => void handleSubmitReminder(e)}>
            <input
              ref={reminderInputRef}
              type="text"
              value={reminderInput}
              onChange={(e) => setReminderInput(e.target.value)}
              placeholder="Call mum tomorrow at 9"
              className="h-7 w-full rounded-[9px] px-2.5 text-[11px] text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none select-text"
              style={{
                backgroundColor: "var(--island-input-bg)",
                border: "1px solid var(--island-hairline)",
              }}
            />
          </form>
        </div>
      </div>
    </div>
  );
}

function ToolbarBtn({
  title,
  onClick,
  children,
}: {
  title: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title}
      aria-label={title}
      className="island-focus-ring flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
    >
      {children}
    </button>
  );
}

/** Lightweight zero-dependency inline renderer for `**bold**`, `*italic*`, `~~strike~~`, and `==highlight==`. */
function renderInlineFormatting(line: string): React.ReactNode {
  const parts = line.split(/(\*\*[^*]+\*\*|==[^=]+==|~~[^~]+~~|\*[^*]+\*)/g);
  return parts.map((part, idx) => {
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return (
        <strong key={idx} className="font-bold">
          {part.slice(2, -2)}
        </strong>
      );
    }
    if (part.startsWith("==") && part.endsWith("==") && part.length > 4) {
      return (
        <mark
          key={idx}
          className="rounded px-1 text-[var(--island-text-primary)]"
          style={{ backgroundColor: "var(--island-badge-warn-bg)" }}
        >
          {part.slice(2, -2)}
        </mark>
      );
    }
    if (part.startsWith("~~") && part.endsWith("~~") && part.length > 4) {
      return (
        <s key={idx} className="opacity-65">
          {part.slice(2, -2)}
        </s>
      );
    }
    if (part.startsWith("*") && part.endsWith("*") && part.length > 2) {
      return (
        <em key={idx} className="italic">
          {part.slice(1, -1)}
        </em>
      );
    }
    return <span key={idx}>{part}</span>;
  });
}
