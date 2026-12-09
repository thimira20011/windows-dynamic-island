import { useCallback, useEffect, useRef, useState } from "react";

interface FluidSliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  /** Optional increment per mouse-wheel notch (defaults to `2` for 0..100 bars, else `step`). */
  wheelStep?: number;
  ariaLabel: string;
  accentColor?: string;
  onChange: (next: number) => void;
  /** Optional callback fired once when pointer drag/click, wheel scroll, or keyboard adjustment completes. */
  onCommit?: (finalValue: number) => void;
}

/**
 * Custom pointer-captured hardware pill slider (no native `<input type="range">` focus theft
 * on mouse click, supports mouse-wheel fine adjustment and WAI-ARIA keyboard navigation).
 */
export function FluidSlider({
  value,
  min,
  max,
  step = 1,
  wheelStep,
  ariaLabel,
  accentColor = "var(--island-text-primary)",
  onChange,
  onCommit,
}: FluidSliderProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const lastValueRef = useRef<number>(value);
  const valueRef = useRef<number>(value);
  const onChangeRef = useRef(onChange);
  const onCommitRef = useRef(onCommit);
  const wheelCommitTimerRef = useRef<number | null>(null);
  const [dragging, setDragging] = useState(false);

  valueRef.current = value;
  onChangeRef.current = onChange;
  onCommitRef.current = onCommit;

  const ratio = max > min ? Math.max(0, Math.min(1, (value - min) / (max - min))) : 0;

  const snapValue = useCallback(
    (raw: number): number => {
      const snapped = Math.round((raw - min) / step) * step + min;
      return Math.max(min, Math.min(max, Number(snapped.toFixed(4))));
    },
    [min, max, step]
  );

  const computeFromClientX = useCallback(
    (clientX: number): number | null => {
      const el = trackRef.current;
      if (!el) return null;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0) return null;
      const frac = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      return snapValue(min + frac * (max - min));
    },
    [min, max, snapValue]
  );

  // Non-passive wheel listener so scrolling over any bar adjusts its value smoothly without
  // scrolling parent panels, debouncing `onCommit` to avoid hammering SQLite or DDC/CI.
  useEffect(() => {
    const el = trackRef.current;
    if (!el) return;
    const effectiveWheelStep = wheelStep ?? (max - min >= 50 ? Math.max(step, 2) : step);

    const handleWheel = (e: WheelEvent) => {
      const rawDelta = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? -e.deltaY : e.deltaX;
      if (rawDelta === 0) return;
      e.preventDefault();
      e.stopPropagation();

      const direction = rawDelta > 0 ? 1 : -1;
      const next = snapValue(valueRef.current + direction * effectiveWheelStep);
      if (next === valueRef.current) return;

      valueRef.current = next;
      lastValueRef.current = next;
      onChangeRef.current(next);

      if (wheelCommitTimerRef.current !== null) {
        window.clearTimeout(wheelCommitTimerRef.current);
      }
      wheelCommitTimerRef.current = window.setTimeout(() => {
        wheelCommitTimerRef.current = null;
        onCommitRef.current?.(valueRef.current);
      }, 180);
    };

    el.addEventListener("wheel", handleWheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", handleWheel);
      if (wheelCommitTimerRef.current !== null) {
        window.clearTimeout(wheelCommitTimerRef.current);
        wheelCommitTimerRef.current = null;
      }
    };
  }, [max, min, snapValue, step, wheelStep]);

  const handleKeyDown = (e: React.KeyboardEvent) => {
    const pageStep = Math.max(step, (max - min) / 10);
    let next: number | null = null;
    switch (e.key) {
      case "ArrowRight":
      case "ArrowUp":
        next = snapValue(value + step);
        break;
      case "ArrowLeft":
      case "ArrowDown":
        next = snapValue(value - step);
        break;
      case "PageUp":
        next = snapValue(value + pageStep);
        break;
      case "PageDown":
        next = snapValue(value - pageStep);
        break;
      case "Home":
        next = min;
        break;
      case "End":
        next = max;
        break;
      default:
        return;
    }
    e.preventDefault();
    lastValueRef.current = next;
    onChange(next);
    onCommit?.(next);
  };

  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={0}
      aria-label={ariaLabel}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      onKeyDown={handleKeyDown}
      onPointerDown={(e) => {
        // Keep mouse pointer interactions non-activating so Windows foreground focus is never stolen.
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(true);
        const next = computeFromClientX(e.clientX);
        if (next !== null) {
          lastValueRef.current = next;
          onChange(next);
        }
      }}
      onPointerMove={(e) => {
        if (!dragging) return;
        const next = computeFromClientX(e.clientX);
        if (next !== null) {
          lastValueRef.current = next;
          onChange(next);
        }
      }}
      onPointerUp={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
        const finalVal = computeFromClientX(e.clientX) ?? lastValueRef.current;
        setDragging(false);
        onCommit?.(finalVal);
      }}
      onPointerCancel={() => setDragging(false)}
      className="island-focus-ring group relative flex h-5 flex-1 cursor-pointer touch-none items-center rounded-full"
    >
      {/* Background rail */}
      <div
        className="relative h-[5px] w-full overflow-hidden rounded-full transition-[height] duration-150 group-hover:h-[6px]"
        style={{ backgroundColor: "var(--island-track)" }}
      >
        {/* Active fill */}
        <div
          className="h-full rounded-full"
          style={{
            width: `${ratio * 100}%`,
            backgroundColor: accentColor,
            transition: dragging ? "none" : "width 90ms ease-out",
          }}
        />
      </div>

      {/* Tactile thumb pill — uses inline transform ONLY (no Tailwind translate-* utilities,
          because Tailwind v4 emits the separate CSS `translate` property which stacks with `transform`). */}
      <span
        className="pointer-events-none absolute top-1/2 h-3 w-3 rounded-full"
        style={{
          left: `${ratio * 100}%`,
          backgroundColor: "#ffffff",
          border: "1px solid rgba(15, 23, 42, 0.25)",
          boxShadow: "0 1px 4px rgba(0, 0, 0, 0.35)",
          transform: dragging
            ? "translate(-50%, -50%) scale(1.18)"
            : "translate(-50%, -50%) scale(0.96)",
          transition: dragging
            ? "transform 120ms ease-out"
            : "left 90ms ease-out, transform 150ms ease-out",
        }}
      />
    </div>
  );
}
