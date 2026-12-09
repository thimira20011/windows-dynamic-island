import { memo, useId } from "react";

interface NetworkSparklineProps {
  downHistory: readonly number[];
  upHistory: readonly number[];
  width: number;
  height: number;
  className?: string;
}

const MIN_CEILING_BPS = 64 * 1024; // 64 KB/s floor keeps tiny background noise calm near baseline

function buildSeriesPaths(
  values: readonly number[],
  width: number,
  height: number,
  ceiling: number
): { line: string; area: string } {
  const count = Math.max(2, values.length);
  const padTop = 2.5;
  const padBottom = 1.5;
  const usableH = Math.max(1, height - padTop - padBottom);
  const stepX = width / (count - 1);

  const pts: Array<[number, number]> = [];
  for (let i = 0; i < count; i++) {
    const raw = i < values.length ? values[i] : 0;
    // Mild square-root compression lets both KB/s bursts and multi-MB/s transfers read clearly.
    const ratio = Math.min(1, Math.sqrt(Math.max(0, raw) / ceiling));
    const x = i * stepX;
    const y = height - padBottom - ratio * usableH;
    pts.push([x, y]);
  }

  let line = `M ${pts[0][0].toFixed(1)} ${pts[0][1].toFixed(1)}`;
  for (let i = 1; i < pts.length; i++) {
    const prev = pts[i - 1];
    const curr = pts[i];
    const midX = ((prev[0] + curr[0]) * 0.5).toFixed(1);
    line += ` Q ${prev[0].toFixed(1)} ${prev[1].toFixed(1)} ${midX} ${((prev[1] + curr[1]) * 0.5).toFixed(1)}`;
  }
  const last = pts[pts.length - 1];
  line += ` L ${last[0].toFixed(1)} ${last[1].toFixed(1)}`;

  const area = `${line} L ${width.toFixed(1)} ${height.toFixed(1)} L 0 ${height.toFixed(1)} Z`;
  return { line, area };
}

/**
 * Pure SVG dual-channel hardware oscilloscope trace for real-time Download (sky) and Upload (emerald).
 * Uses theme-aware CSS tokens so it remains crisp across OLED Black, Liquid Glass, and Daylight.
 */
export const NetworkSparkline = memo(function NetworkSparkline({
  downHistory,
  upHistory,
  width,
  height,
  className = "",
}: NetworkSparklineProps) {
  const uid = useId().replace(/:/g, "");
  let peak = MIN_CEILING_BPS;
  for (let i = 0; i < downHistory.length; i++) {
    if (downHistory[i] > peak) peak = downHistory[i];
  }
  for (let i = 0; i < upHistory.length; i++) {
    if (upHistory[i] > peak) peak = upHistory[i];
  }

  const down = buildSeriesPaths(downHistory, width, height, peak);
  const up = buildSeriesPaths(upHistory, width, height, peak);

  const downGradId = `net-down-${uid}`;
  const upGradId = `net-up-${uid}`;

  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      className={`block overflow-visible ${className}`}
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={downGradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="var(--island-accent-sky)" stopOpacity="0.34" />
          <stop offset="100%" stopColor="var(--island-accent-sky)" stopOpacity="0.02" />
        </linearGradient>
        <linearGradient id={upGradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="var(--island-accent-emerald)" stopOpacity="0.28" />
          <stop offset="100%" stopColor="var(--island-accent-emerald)" stopOpacity="0.01" />
        </linearGradient>
      </defs>

      {/* Subtle mid-scale instrument reticle */}
      <line
        x1="0"
        y1={(height * 0.5).toFixed(1)}
        x2={width}
        y2={(height * 0.5).toFixed(1)}
        stroke="var(--island-hairline)"
        strokeWidth="0.75"
        strokeDasharray="2 3"
      />

      <path d={down.area} fill={`url(#${downGradId})`} />
      <path d={up.area} fill={`url(#${upGradId})`} />

      <path
        d={up.line}
        fill="none"
        stroke="var(--island-accent-emerald)"
        strokeWidth="1.25"
        strokeLinecap="round"
        strokeLinejoin="round"
        opacity="0.9"
      />
      <path
        d={down.line}
        fill="none"
        stroke="var(--island-accent-sky)"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
});
