import type { TextStats } from "../types";

const utf8Encoder = new TextEncoder();

/**
 * Pure synchronous text statistics matching `island_core::analyze_text` without IPC roundtrips.
 */
export function analyzeTextLocal(input: string): TextStats {
  if (input.length === 0) {
    return { chars: 0, words: 0, lines: 0, bytes: 0 };
  }

  let chars = 0;
  for (const _cp of input) {
    chars += 1;
  }

  const trimmed = input.trim();
  const words = trimmed.length === 0 ? 0 : trimmed.split(/\s+/).length;

  let lines = 1;
  for (let i = 0; i < input.length; i++) {
    if (input.charCodeAt(i) === 10) {
      lines += 1;
    }
  }
  if (input.endsWith("\n")) {
    lines -= 1;
  }

  return {
    chars,
    words,
    lines,
    bytes: utf8Encoder.encode(input).length,
  };
}
