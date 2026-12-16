import { describe, expect, it } from "vitest";
import type { IslandShape } from "../types";
import { buildIslandPath, buildTopNotchPath, shapeUsesShoulders } from "./notchGeometry";

const ALL_SHAPES: ReadonlyArray<IslandShape> = [
  "notch",
  "floatingPill",
  "flushCapsule",
  "chamfer",
  "squircle",
];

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

describe("buildIslandPath", () => {
  it("marks only notch as using concave outer shoulders", () => {
    expect(shapeUsesShoulders("notch")).toBe(true);
    expect(shapeUsesShoulders("floatingPill")).toBe(false);
    expect(shapeUsesShoulders("flushCapsule")).toBe(false);
    expect(shapeUsesShoulders("chamfer")).toBe(false);
    expect(shapeUsesShoulders("squircle")).toBe(false);
  });

  it("generates distinct closed finite SVG paths for all 5 shapes across compact, expanded, and tucked sizes", () => {
    const dims: ReadonlyArray<[number, number, number, number]> = [
      [92, 4, 5, 3], // dodged sliver
      [112, 6, 6, 4], // stealth sliver
      [296, 38, 13, 18], // compact pill
      [688, 358, 18, 24], // expanded hub
    ];

    for (const [w, h, sr, br] of dims) {
      const seen = new Set<string>();
      for (const shape of ALL_SHAPES) {
        const d = buildIslandPath(shape, w, h, sr, br);
        expect(d.startsWith("M ")).toBe(true);
        expect(d.endsWith("Z")).toBe(true);
        expect(d).not.toContain("NaN");
        expect(d).not.toContain("Infinity");
        seen.add(d);
      }
      expect(seen.size).toBe(ALL_SHAPES.length);
    }
  });
});
