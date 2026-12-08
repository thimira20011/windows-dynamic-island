import { memo, useEffect, useRef, type RefObject } from "react";

interface LiquidWaveProps {
  width: number;
  active: boolean;
  accentHex: string;
  compact: boolean;
  audioPeakRef: RefObject<number>;
}

const TARGET_FRAME_MS = 32; // ~30 FPS — visually fluid with >60% less GPU paint work than 120 Hz

/**
 * Multi-harmonic WASAPI beat-reactive liquid wave hugging the bottom contour of the island.
 * Hoists gradients and precomputes the taper envelope LUT once per width change, and halts its
 * `requestAnimationFrame` loop completely whenever `active` is false for <1% idle CPU.
 */
export const LiquidWave = memo(function LiquidWave({
  width,
  active,
  accentHex,
  compact,
  audioPeakRef,
}: LiquidWaveProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const height = compact ? 10 : 14;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.round(width * dpr));
    canvas.height = Math.round(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    if (!active) {
      ctx.clearRect(0, 0, width, height);
      return;
    }

    // Hoist gradients once per width/accent change (zero per-frame allocations).
    const fillGrad = ctx.createLinearGradient(0, 0, width, 0);
    fillGrad.addColorStop(0, "transparent");
    fillGrad.addColorStop(0.18, `${accentHex}38`);
    fillGrad.addColorStop(0.5, `${accentHex}5c`);
    fillGrad.addColorStop(0.82, `${accentHex}38`);
    fillGrad.addColorStop(1, "transparent");

    const strokeGrad = ctx.createLinearGradient(0, 0, width, 0);
    strokeGrad.addColorStop(0, "transparent");
    strokeGrad.addColorStop(0.14, `${accentHex}cc`);
    strokeGrad.addColorStop(0.5, accentHex);
    strokeGrad.addColorStop(0.86, `${accentHex}cc`);
    strokeGrad.addColorStop(1, "transparent");

    // Precompute sample X positions & squared-sine corner taper LUT once per width change.
    const step = 3;
    const sampleCount = Math.floor(width / step) + 1;
    const xs = new Float32Array(sampleCount);
    const us = new Float32Array(sampleCount);
    const envs = new Float32Array(sampleCount);
    const ys = new Float32Array(sampleCount);
    for (let i = 0; i < sampleCount; i++) {
      const x = Math.min(width, i * step);
      const u = x / Math.max(1, width);
      const e = Math.sin(u * Math.PI);
      xs[i] = x;
      us[i] = u;
      envs[i] = e * e;
    }

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const baseAmp = compact ? 2.1 : 3.2;
    const baseY = 1.4;
    const lobes = compact ? 5.5 : 8.5;
    const strokeWidth = compact ? 1.4 : 1.75;

    let rafId = 0;
    let lastPaint = 0;
    let smoothPeak = 0.25;
    const start = performance.now();

    const drawFrame = (now: number) => {
      if (!reducedMotion && lastPaint > 0 && now - lastPaint < TARGET_FRAME_MS) {
        rafId = requestAnimationFrame(drawFrame);
        return;
      }
      lastPaint = now;

      // Smoothly track live WASAPI hardware peak level (fast attack, gentle decay).
      const targetPeak = Math.max(0, Math.min(1, audioPeakRef.current || 0));
      const alpha = targetPeak > smoothPeak ? 0.35 : 0.14;
      smoothPeak += (targetPeak - smoothPeak) * alpha;
      const amp = baseAmp * (0.65 + smoothPeak * 1.15);

      const t = reducedMotion ? 0 : (now - start) * 0.0034;
      ctx.clearRect(0, 0, width, height);

      for (let i = 0; i < sampleCount; i++) {
        const u = us[i];
        const primary = Math.sin(u * Math.PI * 2 * lobes + t);
        const harmonic = Math.sin(u * Math.PI * 2 * (lobes * 0.5) - t * 1.35) * 0.45;
        ys[i] = baseY + (primary * 0.65 + harmonic + 0.82) * amp * envs[i];
      }

      // Soft translucent wave skirt
      ctx.beginPath();
      ctx.moveTo(0, 0);
      for (let i = 0; i < sampleCount; i++) {
        ctx.lineTo(xs[i], ys[i]);
      }
      ctx.lineTo(width, 0);
      ctx.closePath();
      ctx.fillStyle = fillGrad;
      ctx.fill();

      // Crisp glowing contour stroke
      ctx.beginPath();
      ctx.moveTo(xs[0], ys[0]);
      for (let i = 1; i < sampleCount; i++) {
        ctx.lineTo(xs[i], ys[i]);
      }
      ctx.strokeStyle = strokeGrad;
      ctx.lineWidth = strokeWidth;
      ctx.stroke();

      if (!reducedMotion) {
        rafId = requestAnimationFrame(drawFrame);
      }
    };

    rafId = requestAnimationFrame(drawFrame);
    return () => cancelAnimationFrame(rafId);
  }, [width, height, active, accentHex, compact, audioPeakRef]);

  return (
    <canvas
      ref={canvasRef}
      style={{ width, height }}
      className="pointer-events-none block"
      aria-hidden="true"
    />
  );
});
