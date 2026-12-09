import { useEffect, useRef } from "react";
import { createSpring, isSpringSettled, stepSpring } from "../lib/liquidSpring";
import { buildTopNotchPath } from "../lib/notchGeometry";

export interface NotchSpringParams {
  initialWidth: number;
  initialHeight: number;
  targetBodyW: number;
  targetBodyH: number;
  targetShoulder: number;
  targetBottom: number;
  expanded: boolean;
  waveH: number;
  onCollapsedSettled: () => void;
}

/**
 * 60-240 Hz zero-rerender liquid spring morph engine driving the SVG notch silhouette and
 * cross-fading compact/expanded layers directly on DOM refs.
 *
 * Promotes `will-change` layers ONLY while the spring is actively animating and resets them
 * to `"auto"` once settled to free WebView2 GPU compositor backing surfaces when idle.
 */
export function useNotchSpring({
  initialWidth,
  initialHeight,
  targetBodyW,
  targetBodyH,
  targetShoulder,
  targetBottom,
  expanded,
  waveH,
  onCollapsedSettled,
}: NotchSpringParams) {
  const shellRef = useRef<HTMLDivElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const fillPathRef = useRef<SVGPathElement | null>(null);
  const grainPathRef = useRef<SVGPathElement | null>(null);
  const specPathRef = useRef<SVGPathElement | null>(null);
  const rimPathRef = useRef<SVGPathElement | null>(null);
  const innerRef = useRef<HTMLDivElement | null>(null);
  const compactLayerRef = useRef<HTMLDivElement | null>(null);
  const expandedLayerRef = useRef<HTMLDivElement | null>(null);
  const onSettledRef = useRef(onCollapsedSettled);
  onSettledRef.current = onCollapsedSettled;

  const springsRef = useRef({
    w: createSpring(initialWidth, 0.1, 0.8),
    h: createSpring(initialHeight, 0.1, 0.8),
    shoulderR: createSpring(13, 0.05, 0.4),
    bottomR: createSpring(18, 0.05, 0.4),
    expandT: createSpring(0, 0.002, 0.01),
    rafId: 0,
  });

  useEffect(() => {
    const sp = springsRef.current;
    sp.w.target = targetBodyW;
    sp.h.target = targetBodyH;
    sp.shoulderR.target = targetShoulder;
    sp.bottomR.target = targetBottom;
    sp.expandT.target = expanded ? 1 : 0;

    const setCompositorHints = (animating: boolean) => {
      if (shellRef.current) {
        shellRef.current.style.willChange = animating ? "width, height" : "auto";
      }
      if (compactLayerRef.current) {
        compactLayerRef.current.style.willChange = animating ? "opacity" : "auto";
      }
      if (expandedLayerRef.current) {
        expandedLayerRef.current.style.willChange = animating ? "opacity, transform" : "auto";
      }
    };

    const applyToDom = () => {
      const curW = Math.max(60, sp.w.value);
      const curH = Math.max(4, sp.h.value);
      const curShoulder = Math.max(2, sp.shoulderR.value);
      const curBottom = Math.max(2, sp.bottomR.value);
      const totalW = curW + curShoulder * 2;
      const d = buildTopNotchPath(curW, curH, curShoulder, curBottom);

      if (shellRef.current) {
        shellRef.current.style.width = `${totalW.toFixed(2)}px`;
        shellRef.current.style.height = `${(curH + waveH).toFixed(2)}px`;
      }
      if (svgRef.current) {
        svgRef.current.setAttribute("width", totalW.toFixed(2));
        svgRef.current.setAttribute("height", curH.toFixed(2));
        svgRef.current.setAttribute("viewBox", `0 0 ${totalW.toFixed(2)} ${curH.toFixed(2)}`);
      }
      if (fillPathRef.current) fillPathRef.current.setAttribute("d", d);
      if (grainPathRef.current) grainPathRef.current.setAttribute("d", d);
      if (specPathRef.current) specPathRef.current.setAttribute("d", d);
      if (rimPathRef.current) rimPathRef.current.setAttribute("d", d);
      if (innerRef.current) {
        innerRef.current.style.width = `${curW.toFixed(2)}px`;
        innerRef.current.style.height = `${curH.toFixed(2)}px`;
      }

      const t = Math.max(0, Math.min(1, sp.expandT.value));
      const compactAlpha = Math.max(0, Math.min(1, 1 - t * 2.5));
      const expandedAlpha = Math.max(0, Math.min(1, (t - 0.25) / 0.75));

      if (compactLayerRef.current) {
        compactLayerRef.current.style.opacity = compactAlpha.toFixed(3);
        compactLayerRef.current.style.pointerEvents = compactAlpha > 0.3 ? "auto" : "none";
      }
      if (expandedLayerRef.current) {
        expandedLayerRef.current.style.opacity = expandedAlpha.toFixed(3);
        expandedLayerRef.current.style.pointerEvents = expandedAlpha > 0.35 ? "auto" : "none";
        const lift = (1 - expandedAlpha) * -5;
        const sc = 0.965 + 0.035 * expandedAlpha;
        expandedLayerRef.current.style.transform = `translate3d(0, ${lift.toFixed(2)}px, 0) scale(${sc.toFixed(4)})`;
      }
    };

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      sp.w.value = sp.w.target;
      sp.h.value = sp.h.target;
      sp.shoulderR.value = sp.shoulderR.target;
      sp.bottomR.value = sp.bottomR.target;
      sp.expandT.value = sp.expandT.target;
      applyToDom();
      setCompositorHints(false);
      if (!expanded) onSettledRef.current();
      return;
    }

    const stiffness = expanded ? 310 : 380;
    const damping = expanded ? 24.8 : 34.5;

    if (sp.rafId) cancelAnimationFrame(sp.rafId);
    setCompositorHints(true);
    let lastTime = performance.now();

    const frame = (now: number) => {
      const dt = (now - lastTime) / 1000;
      lastTime = now;

      const s1 = stepSpring(sp.w, dt, stiffness, damping);
      const s2 = stepSpring(sp.h, dt, stiffness, damping);
      const s3 = stepSpring(sp.shoulderR, dt, stiffness, damping);
      const s4 = stepSpring(sp.bottomR, dt, stiffness, damping);
      const s5 = stepSpring(sp.expandT, dt, stiffness, damping);

      applyToDom();

      if (s1 && s2 && s3 && s4 && s5) {
        sp.rafId = 0;
        setCompositorHints(false);
        if (!expanded && isSpringSettled(sp.expandT)) {
          onSettledRef.current();
        }
        return;
      }
      sp.rafId = requestAnimationFrame(frame);
    };

    sp.rafId = requestAnimationFrame(frame);
    return () => {
      if (sp.rafId) {
        cancelAnimationFrame(sp.rafId);
        sp.rafId = 0;
      }
      setCompositorHints(false);
    };
  }, [targetBodyW, targetBodyH, targetShoulder, targetBottom, expanded, waveH]);

  const spNow = springsRef.current;
  const renderW = Math.max(60, spNow.w.value);
  const renderH = Math.max(4, spNow.h.value);
  const renderShoulder = Math.max(2, spNow.shoulderR.value);
  const renderBottom = Math.max(2, spNow.bottomR.value);

  return {
    refs: {
      shellRef,
      svgRef,
      fillPathRef,
      grainPathRef,
      specPathRef,
      rimPathRef,
      innerRef,
      compactLayerRef,
      expandedLayerRef,
    },
    renderW,
    renderH,
    initialTotalW: renderW + renderShoulder * 2,
    initialPath: buildTopNotchPath(renderW, renderH, renderShoulder, renderBottom),
  };
}
