import { describe, expect, it } from "vitest";
import { buildTopNotchPath } from "./notchGeometry";

describe("buildTopNotchPath", () => {
  it("produces a closed top-attached SVG path spanning bodyWidth + 2 * shoulderRadius", () => {
    const path = buildTopNotchPath(240, 38, 12, 18);
    expect(path.startsWith("M 0 0")).toBe(true);
    expect(path.endsWith("Z")).toBe(true);
    expect(path).toContain("Q 252 0 264 0");
  });

  it("clamps oversized radii safely without producing negative segments", () => {
    const path = buildTopNotchPath(100, 30, 80, 90);
    expect(path).not.toContain("NaN");
    expect(path.endsWith("Z")).toBe(true);
  });
});
