/**
 * Sub-stepped 1D damped harmonic oscillator for 60-240 Hz Dynamic Island liquid morphing.
 * Drives DOM SVG/container attributes directly via RAF with zero React re-renders and
 * halts completely (0% CPU) the instant all dimensions settle.
 */
export interface SpringChannel {
  value: number;
  velocity: number;
  target: number;
  posEps: number;
  velEps: number;
}

const MAX_SUBSTEP = 1 / 240;
const MAX_FRAME_DT = 1 / 20;

export function createSpring(
  initial: number,
  posEps = 0.08,
  velEps = 0.6
): SpringChannel {
  return {
    value: initial,
    velocity: 0,
    target: initial,
    posEps,
    velEps,
  };
}

export function isSpringSettled(ch: SpringChannel): boolean {
  return (
    Math.abs(ch.value - ch.target) <= ch.posEps &&
    Math.abs(ch.velocity) <= ch.velEps
  );
}

export function stepSpring(
  ch: SpringChannel,
  dt: number,
  stiffness: number,
  damping: number
): boolean {
  if (!Number.isFinite(dt) || dt <= 0) {
    return isSpringSettled(ch);
  }
  if (isSpringSettled(ch)) {
    ch.value = ch.target;
    ch.velocity = 0;
    return true;
  }

  let remaining = Math.min(dt, MAX_FRAME_DT);
  while (remaining > 0) {
    const h = Math.min(remaining, MAX_SUBSTEP);
    const disp = ch.value - ch.target;
    const accel = -stiffness * disp - damping * ch.velocity;
    ch.velocity += accel * h;
    ch.value += ch.velocity * h;
    remaining -= h;
  }

  if (isSpringSettled(ch)) {
    ch.value = ch.target;
    ch.velocity = 0;
    return true;
  }
  return false;
}
