import { memo, useEffect, useRef, useState } from "react";

interface WavyMediaProgressProps {
  positionSecs: number;
  durationSecs: number;
  isPlaying: boolean;
  accentColor: string;
}

const HEIGHT = 16;
const CY = HEIGHT / 2;
const PAD_X = 3;
const WAVELENGTH = 15;
const TARGET_AMP = 2.65;
const FRAME_INTERVAL_MS = 33; // ~30 FPS smooth wave with minimal CPU/GPU cost

function buildWavePath(endX: number, phase: number, amp: number): string {
  const span = endX - PAD_X;
  if (span <= 1) {
    return `M ${PAD_X} ${CY}`;
  }
  if (amp < 0.08) {
    return `M ${PAD_X} ${CY} L ${endX.toFixed(1)} ${CY}`;
  }

  const step = 2.5;
  const k = (Math.PI * 2) / WAVELENGTH;
  const parts: string[] = [];
  let x = PAD_X;
  while (x < endX) {
    const distStart = x - PAD_X;
    const distEnd = endX - x;
    const edgeTaper = Math.min(1, distStart / 6, distEnd / 6);
    const y = CY + Math.sin(x * k - phase) * amp * edgeTaper;
    parts.push(`${parts.length === 0 ? "M" : "L"} ${x.toFixed(1)} ${y.toFixed(2)}`);
    x += step;
  }
  parts.push(`L ${endX.toFixed(1)} ${CY}`);
  return parts.join(" ");
}

/**
 * YouTube Music-style visual-only animated wavy progress bar.
 *
 * Animates a traveling sine wave along the elapsed track while playing via direct SVG DOM ref
 * mutations (zero React re-renders per frame), smoothly flattens to a calm line when paused,
 * and halts `requestAnimationFrame` completely at rest (0% CPU).
 */
export const WavyMediaProgress = memo(function WavyMediaProgress({
  positionSecs,
  durationSecs,
  isPlaying,
  accentColor,
}: WavyMediaProgressProps) {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const glowPathRef = useRef<SVGPathElement | null>(null);
  const wavePathRef = useRef<SVGPathElement | null>(null);
  const [width, setWidth] = useState(280);

  const ratio = durationSecs > 0 ? Math.max(0, Math.min(1, positionSecs / durationSecs)) : 0;
  const usable = Math.max(10, width - PAD_X * 2);
  const playheadX = PAD_X + usable * ratio;
  const waveEndX = Math.max(PAD_X, playheadX - 3.5);
  const trackStartX = Math.min(width - PAD_X, playheadX + 4.5);

  const phaseRef = useRef(0);
  const ampRef = useRef(isPlaying ? TARGET_AMP : 0);
  const waveEndRef = useRef(waveEndX);
  waveEndRef.current = waveEndX;

  useEffect(() => {
    const el = wrapRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const update = () => {
      const w = Math.round(el.getBoundingClientRect().width);
      if (w >= 40) setWidth(w);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const apply = () => {
      const d = buildWavePath(waveEndRef.current, phaseRef.current, ampRef.current);
      if (wavePathRef.current) wavePathRef.current.setAttribute("d", d);
      if (glowPathRef.current) glowPathRef.current.setAttribute("d", d);
    };

    if (reducedMotion) {
      ampRef.current = 0;
      apply();
      return;
    }

    const targetAmp = isPlaying && waveEndRef.current > PAD_X + 2 ? TARGET_AMP : 0;
    if (targetAmp === 0 && ampRef.current < 0.08) {
      ampRef.current = 0;
      apply();
      return;
    }

    let rafId = 0;
    let lastTime = performance.now();
    let lastDraw = 0;

    const tick = (now: number) => {
      const dt = Math.min(0.08, Math.max(0.001, (now - lastTime) / 1000));
      lastTime = now;

      ampRef.current += (targetAmp - ampRef.current) * Math.min(1, dt * 10);
      if (ampRef.current > 0.05) {
        phaseRef.current = (phaseRef.current + dt * 4.4) % (Math.PI * 200);
      }

      if (now - lastDraw >= FRAME_INTERVAL_MS) {
        lastDraw = now;
        apply();
      }

      if (targetAmp === 0 && ampRef.current < 0.08) {
        ampRef.current = 0;
        apply();
        return;
      }
      rafId = requestAnimationFrame(tick);
    };

    apply();
    rafId = requestAnimationFrame(tick);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, [isPlaying, width, ratio]);

  const initialPath = buildWavePath(waveEndX, phaseRef.current, isPlaying ? ampRef.current : 0);

  return (
    <div
      ref={wrapRef}
      role="progressbar"
      aria-label="Track progress"
      aria-valuemin={0}
      aria-valuemax={Math.round(durationSecs)}
      aria-valuenow={Math.round(positionSecs)}
      className="relative flex h-4 w-full items-center select-none"
    >
      <svg
        width={width}
        height={HEIGHT}
        viewBox={`0 0 ${width} ${HEIGHT}`}
        className="block h-full w-full overflow-visible"
        aria-hidden="true"
      >
        {/* Calm straight remaining track */}
        {trackStartX < width - PAD_X && (
          <line
            x1={trackStartX}
            y1={CY}
            x2={width - PAD_X}
            y2={CY}
            stroke="var(--island-track)"
            strokeWidth="2.4"
            strokeLinecap="round"
          />
        )}

        {/* Soft ambient glow underneath active wave */}
        <path
          ref={glowPathRef}
          d={initialPath}
          fill="none"
          stroke={accentColor}
          strokeWidth="5"
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={isPlaying ? 0.24 : 0.1}
        />

        {/* Active animated wavy elapsed track */}
        <path
          ref={wavePathRef}
          d={initialPath}
          fill="none"
          stroke={accentColor}
          strokeWidth="2.4"
          strokeLinecap="round"
          strokeLinejoin="round"
        />

        {/* Sleek visual playhead pill cap (clearly non-draggable indicator) */}
        <rect
          x={Math.max(PAD_X - 1, Math.min(width - PAD_X - 2, playheadX - 1.5))}
          y={CY - 5}
          width="3"
          height="10"
          rx="1.5"
          fill={accentColor}
          style={{
            filter: isPlaying ? `drop-shadow(0 0 4px ${accentColor})` : "none",
          }}
        />
      </svg>
    </div>
  );
});
