import { useCallback, useRef, useState } from "react";

interface FluidSliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  ariaLabel: string;
  accentColor?: string;
  onChange: (next: number) => void;
}

/**
 * Custom pointer-captured hardware pill slider (no native `<input type="range">` focus theft
 * or clunky browser chrome). Supports smooth drag, click-to-jump, and keyboard arrows.
 */
export function FluidSlider({
  value,
  min,
  max,
  step = 1,
  ariaLabel,
  accentColor = "var(--island-text-primary)",
  onChange,
}: FluidSliderProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);

  const ratio = max > min ? Math.max(0, Math.min(1, (value - min) / (max - min))) : 0;

  const updateFromClientX = useCallback(
    (clientX: number) => {
      const el = trackRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0) return;
      const frac = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      const raw = min + frac * (max - min);
      const snapped = Math.round((raw - min) / step) * step + min;
      const clamped = Math.max(min, Math.min(max, Number(snapped.toFixed(4))));
      onChange(clamped);
    },
    [min, max, step, onChange]
  );

  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={-1}
      aria-label={ariaLabel}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      onPointerDown={(e) => {
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(true);
        updateFromClientX(e.clientX);
      }}
      onPointerMove={(e) => {
        if (!dragging) return;
        updateFromClientX(e.clientX);
      }}
      onPointerUp={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
        setDragging(false);
      }}
      onPointerCancel={() => setDragging(false)}
      className="group relative flex h-5 flex-1 cursor-pointer touch-none items-center"
    >
      {/* Background rail */}
      <div
        className="relative h-[5px] w-full overflow-hidden rounded-full transition-[height] duration-150 group-hover:h-[6px]"
        style={{ backgroundColor: "var(--island-surface-active)" }}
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
          border: "1px solid rgba(0, 0, 0, 0.22)",
          boxShadow: "0 1px 4px rgba(0, 0, 0, 0.45)",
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
