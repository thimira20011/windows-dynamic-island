import { ClipboardPaste, Copy, Eraser } from "lucide-react";
import { useEffect, useState } from "react";
import { analyzeTextTool, transformTextTool } from "../lib/bridge";
import type { TextStats, TextTransformKind } from "../types";

interface TextToolsTabProps {
  latestClipText: string | null;
  onPasteIntoActive: (text: string) => void;
  onNotice: (msg: string) => void;
}

const TRANSFORMS: ReadonlyArray<{ kind: TextTransformKind; label: string }> = [
  { kind: "upper", label: "UPPER" },
  { kind: "lower", label: "lower" },
  { kind: "title", label: "Title" },
  { kind: "camelCase", label: "camelCase" },
  { kind: "snakeCase", label: "snake_case" },
  { kind: "kebabCase", label: "kebab-case" },
  { kind: "trimClean", label: "Clean" },
  { kind: "sortDedupLines", label: "Sort/Dedup" },
  { kind: "jsonPretty", label: "JSON Pretty" },
  { kind: "jsonMinify", label: "JSON Min" },
  { kind: "urlEncode", label: "URL Enc" },
  { kind: "urlDecode", label: "URL Dec" },
  { kind: "base64Encode", label: "B64 Enc" },
  { kind: "base64Decode", label: "B64 Dec" },
  { kind: "sha256Hex", label: "SHA-256" },
];

export function TextToolsTab({
  latestClipText,
  onPasteIntoActive,
  onNotice,
}: TextToolsTabProps) {
  const [text, setText] = useState("");
  const [stats, setStats] = useState<TextStats>({
    chars: 0,
    words: 0,
    lines: 0,
    bytes: 0,
  });

  useEffect(() => {
    let active = true;
    void analyzeTextTool(text).then((s) => {
      if (active) setStats(s);
    });
    return () => {
      active = false;
    };
  }, [text]);

  const applyTransform = async (kind: TextTransformKind) => {
    try {
      const result = await transformTextTool(text, kind);
      setText(result);
    } catch (err) {
      onNotice(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="tab-enter flex h-[264px] flex-col gap-2">
      <div className="flex flex-wrap gap-1.5">
        {TRANSFORMS.map(({ kind, label }) => (
          <button
            key={kind}
            type="button"
            onClick={() => void applyTransform(kind)}
            className="cursor-pointer rounded-[8px] px-2 py-1 text-[11px] font-medium text-[var(--island-text-primary)] transition-all duration-150 hover:bg-[var(--island-surface-hover)] active:scale-95"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            {label}
          </button>
        ))}
      </div>

      <textarea
        value={text}
        onChange={(e) => setText(e.target.value)}
        placeholder="Type or load text from clipboard to transform offline…"
        className="island-scroll font-mono-tabular flex-1 resize-none rounded-[13px] p-3 text-[12px] leading-relaxed text-[var(--island-text-primary)] placeholder:text-[var(--island-text-muted)] outline-none select-text"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      />

      <div className="flex items-center justify-between text-[11px]">
        <span className="font-mono-tabular text-[var(--island-text-muted)]">
          {stats.chars} chars · {stats.words} words · {stats.lines} lines · {stats.bytes} B
        </span>
        <div className="flex items-center gap-1.5">
          {text.length > 0 && (
            <button
              type="button"
              onClick={() => setText("")}
              className="flex cursor-pointer items-center gap-1 rounded-[8px] px-2 py-1 font-medium text-[var(--island-text-muted)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
              title="Clear scratchpad"
            >
              <Eraser className="h-3 w-3" strokeWidth={1.8} />
            </button>
          )}
          {latestClipText && (
            <button
              type="button"
              onClick={() => setText(latestClipText)}
              className="flex cursor-pointer items-center gap-1 rounded-[8px] px-2.5 py-1 font-medium text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <ClipboardPaste className="h-3 w-3" strokeWidth={1.8} />
              From Clipboard
            </button>
          )}
          <button
            type="button"
            disabled={text.length === 0}
            onClick={() => {
              onPasteIntoActive(text);
              onNotice("Pasted into active window");
            }}
            className="flex cursor-pointer items-center gap-1 rounded-[8px] px-2.5 py-1 font-semibold transition-all hover:opacity-90 active:scale-95 disabled:opacity-40"
            style={{
              backgroundColor: "var(--island-play-bg)",
              color: "var(--island-play-fg)",
            }}
          >
            <Copy className="h-3 w-3" strokeWidth={1.85} />
            Paste Result
          </button>
        </div>
      </div>
    </div>
  );
}
