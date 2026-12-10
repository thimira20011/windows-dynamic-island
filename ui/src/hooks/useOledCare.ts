import { useEffect, useState } from "react";
import type { OledCareSettings } from "../types";

const PIXEL_SHIFT_ORBIT: ReadonlyArray<{ x: number; y: number }> = [
  { x: 0, y: 0 },
  { x: 2, y: 0 },
  { x: 2, y: 1 },
  { x: 0, y: 1 },
  { x: -2, y: 1 },
  { x: -2, y: 0 },
];

export interface OledCareState {
  isStealthCollapsed: boolean;
  isOledDimmed: boolean;
  pixelShift: { x: number; y: number };
}

/** Pure flag resolver for OLED Care idle states (tested directly). */
export function resolveOledCareFlags(
  oledCare: OledCareSettings,
  expanded: boolean,
  isOledIdle: boolean
): { isStealthCollapsed: boolean; isOledDimmed: boolean } {
  const activeIdle = !expanded && isOledIdle && oledCare.enabled;
  return {
    isStealthCollapsed: activeIdle && oledCare.idleBehavior === "stealthCollapse",
    isOledDimmed: activeIdle && oledCare.idleBehavior === "dim",
  };
}

/**
 * Manages hardware OLED burn-in protection (idle dim / stealth collapse + subtle ±2px pixel shift).
 * Automatically suspends timers whenever the overlay is hidden behind a fullscreen app.
 */
export function useOledCare(
  oledCare: OledCareSettings,
  expanded: boolean,
  hovered: boolean,
  pinned: boolean,
  hasHighPriorityActivity: boolean,
  fullscreenHidden: boolean
): OledCareState {
  const [isOledIdle, setIsOledIdle] = useState(false);
  const [shiftStep, setShiftStep] = useState(0);

  useEffect(() => {
    if (
      !oledCare.enabled ||
      oledCare.idleBehavior === "off" ||
      expanded ||
      hovered ||
      pinned ||
      hasHighPriorityActivity ||
      fullscreenHidden
    ) {
      setIsOledIdle(false);
      return;
    }
    const ms = Math.max(10, oledCare.idleTimeoutSecs) * 1000;
    const id = window.setTimeout(() => setIsOledIdle(true), ms);
    return () => window.clearTimeout(id);
  }, [
    oledCare.enabled,
    oledCare.idleBehavior,
    oledCare.idleTimeoutSecs,
    expanded,
    hovered,
    pinned,
    hasHighPriorityActivity,
    fullscreenHidden,
  ]);

  useEffect(() => {
    if (!oledCare.enabled || !oledCare.pixelShift || expanded || fullscreenHidden) {
      return;
    }
    const id = window.setInterval(() => {
      setShiftStep((prev) => (prev + 1) % PIXEL_SHIFT_ORBIT.length);
    }, 60_000);
    return () => window.clearInterval(id);
  }, [oledCare.enabled, oledCare.pixelShift, expanded, fullscreenHidden]);

  const { isStealthCollapsed, isOledDimmed } = resolveOledCareFlags(
    oledCare,
    expanded,
    isOledIdle
  );

  return {
    isStealthCollapsed,
    isOledDimmed,
    pixelShift:
      oledCare.enabled && oledCare.pixelShift
        ? PIXEL_SHIFT_ORBIT[shiftStep]
        : PIXEL_SHIFT_ORBIT[0],
  };
}
