import { describe, expect, it } from "vitest";
import { analyzeTextLocal } from "./textStats";

describe("analyzeTextLocal", () => {
  it("returns zeros for empty text", () => {
    expect(analyzeTextLocal("")).toEqual({ chars: 0, words: 0, lines: 0, bytes: 0 });
  });

  it("counts Unicode code points, UTF-8 bytes, words, and lines accurately", () => {
    const sample = "Hello 🌍\nsecond line";
    expect(analyzeTextLocal(sample)).toEqual({
      chars: 19,
      words: 4,
      lines: 2,
      bytes: 22,
    });
  });

  it("handles trailing newlines and whitespace-only strings", () => {
    expect(analyzeTextLocal("one\ntwo\n")).toEqual({
      chars: 8,
      words: 2,
      lines: 2,
      bytes: 8,
    });
    expect(analyzeTextLocal("   \t  ")).toEqual({
      chars: 6,
      words: 0,
      lines: 1,
      bytes: 6,
    });
  });
});
