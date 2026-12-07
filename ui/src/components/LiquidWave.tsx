import { useEffect, useRef } from "react";

interface LiquidWaveProps {
  width: number;
  active: boolean;
  accentHex: string;
  compact: boolean;
}

/**
 * Multi-harmonic sinusoidal liquid wave hugging the bottom contour of the Dynamic Island.
 * Automatically pauses its animation frame loop whenever `active` is false to maintain <1% idle CPU.
 */
export function LiquidWave({ width, active, accentHex, compact }: LiquidWaveProps) {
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

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let rafId = 0;
    const start = performance.now();

    const drawFrame = (now: number) => {
      const t = reducedMotion ? 0 : (now - start) * 0.0032;
      ctx.clearRect(0, 0, width, height);

      const amp = compact ? 2.6 : 4.2;
      const baseY = 1.5;
      const lobes = compact ? 5.5 : 8.5;

      // Soft translucent wave skirt
      ctx.beginPath();
      ctx.moveTo(0, 0);
      const step = 3;
      for (let x = 0; x <= width; x += step) {
        const u = x / width;
        // Taper smoothly to zero at left & right bottom corners
        const envelope = Math.sin(u * Math.PI);
        const envSmooth = envelope * envelope;
        const primary = Math.sin(u * Math.PI * 2 * lobes + t);
        const harmonic = Math.sin(u * Math.PI * 2 * (lobes * 0.5) - t * 1.35) * 0.42;
        const y = baseY + (primary * 0.65 + harmonic + 0.85) * amp * envSmooth;
        ctx.lineTo(x, y);
      }
      ctx.lineTo(width, 0);
      ctx.closePath();

      const fillGrad = ctx.createLinearGradient(0, 0, width, 0);
      fillGrad.addColorStop(0, "transparent");
      fillGrad.addColorStop(0.18, `${accentHex}38`);
      fillGrad.addColorStop(0.5, `${accentHex}58`);
      fillGrad.addColorStop(0.82, `${accentHex}38`);
      fillGrad.addColorStop(1, "transparent");
      ctx.fillStyle = fillGrad;
      ctx.fill();

      // Crisp glowing contour stroke
      ctx.beginPath();
      for (let x = 0; x <= width; x += step) {
        const u = x / width;
        const envelope = Math.sin(u * Math.PI);
        const envSmooth = envelope * envelope;
        const primary = Math.sin(u * Math.PI * 2 * lobes + t);
        const harmonic = Math.sin(u * Math.PI * 2 * (lobes * 0.5) - t * 1.35) * 0.42;
        const y = baseY + (primary * 0.65 + harmonic + 0.85) * amp * envSmooth;
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }

      const strokeGrad = ctx.createLinearGradient(0, 0, width, 0);
      strokeGrad.addColorStop(0, "transparent");
      strokeGrad.addColorStop(0.14, `${accentHex}cc`);
      strokeGrad.addColorStop(0.5, accentHex);
      strokeGrad.addColorStop(0.86, `${accentHex}cc`);
      strokeGrad.addColorStop(1, "transparent");
      ctx.strokeStyle = strokeGrad;
      ctx.lineWidth = compact ? 1.4 : 1.75;
      ctx.stroke();

      if (!reducedMotion) {
        rafId = requestAnimationFrame(drawFrame);
      }
    };

    rafId = requestAnimationFrame(drawFrame);
    return () => cancelAnimationFrame(rafId);
  }, [width, height, active, accentHex, compact]);

  return (
    <canvas
      ref={canvasRef}
      style={{ width, height }}
      className="pointer-events-none block"
      aria-hidden="true"
    />
  );
}
