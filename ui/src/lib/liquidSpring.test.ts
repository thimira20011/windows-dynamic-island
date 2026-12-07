import { describe, expect, it } from "vitest";
import { createSpring, isSpringSettled, stepSpring } from "./liquidSpring";

describe("liquidSpring", () => {
  it("expands with subtle elastic overshoot and settles cleanly", () => {
    const ch = createSpring(216);
    ch.target = 684;

    let peak = 216;
    for (let i = 0; i < 180; i++) {
      stepSpring(ch, 1 / 60, 310, 24.5);
      peak = Math.max(peak, ch.value);
    }

    expect(peak).toBeGreaterThan(684);
    expect(isSpringSettled(ch)).toBe(true);
    expect(ch.value).toBe(684);
  });

  it("contracts cleanly back to compact without oscillation", () => {
    const ch = createSpring(684);
    ch.target = 216;

    for (let i = 0; i < 180; i++) {
      stepSpring(ch, 1 / 60, 380, 35.0);
    }

    expect(isSpringSettled(ch)).toBe(true);
    expect(ch.value).toBe(216);
  });
});
