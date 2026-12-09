import {
  ArrowUpRight,
  Check,
  Copy,
  Download,
  EyeOff,
  Inbox,
  Loader2,
  Pen,
  Pipette,
  QrCode,
  Redo2,
  ScanText,
  Square,
  Type,
  Undo2,
  Video,
  X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelCaptureOverlay,
  copyAnnotatedPng,
  getCaptureImage,
  getCaptureSession,
  pickScreenColor,
  runOcrOnRegion,
  saveAnnotatedPng,
  scanQrOnRegion,
  sendAnnotatedPngToShelf,
  startScreenRecording,
} from "../lib/bridge";
import type { CaptureRect, CaptureSession, RecordingFormat } from "../types";

type MarkupTool = "arrow" | "rect" | "pen" | "blur" | "text";

type MarkupOp =
  | { kind: "arrow"; color: string; x1: number; y1: number; x2: number; y2: number }
  | { kind: "rect"; color: string; x: number; y: number; w: number; h: number }
  | { kind: "blur"; x: number; y: number; w: number; h: number }
  | { kind: "pen"; color: string; points: Array<[number, number]> }
  | { kind: "text"; color: string; x: number; y: number; text: string };

const MARKUP_COLORS = ["#f87171", "#fbbf24", "#34d399", "#38bdf8", "#ffffff"] as const;

function rgbToHex(r: number, g: number, b: number): string {
  const h = (n: number) => n.toString(16).padStart(2, "0").toUpperCase();
  return `#${h(r)}${h(g)}${h(b)}`;
}

function rgbToHsl(r: number, g: number, b: number): string {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  const d = max - min;
  let h = 0;
  let s = 0;
  if (d > 1e-6) {
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
  }
  return `hsl(${Math.round((h + 360) % 360)}, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)`;
}

function drawArrow(
  ctx: CanvasRenderingContext2D,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  color: string,
  lineWidth: number
) {
  const head = Math.max(12, lineWidth * 4);
  const angle = Math.atan2(y2 - y1, x2 - x1);
  ctx.save();
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = lineWidth;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x2, y2);
  ctx.stroke();

  ctx.beginPath();
  ctx.moveTo(x2, y2);
  ctx.lineTo(x2 - head * Math.cos(angle - Math.PI / 6), y2 - head * Math.sin(angle - Math.PI / 6));
  ctx.lineTo(x2 - head * Math.cos(angle + Math.PI / 6), y2 - head * Math.sin(angle + Math.PI / 6));
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

function pixelateRegion(
  ctx: CanvasRenderingContext2D,
  baseCanvas: HTMLCanvasElement,
  x: number,
  y: number,
  w: number,
  h: number
) {
  const rx = Math.max(0, Math.floor(Math.min(x, x + w)));
  const ry = Math.max(0, Math.floor(Math.min(y, y + h)));
  const rw = Math.min(baseCanvas.width - rx, Math.ceil(Math.abs(w)));
  const rh = Math.min(baseCanvas.height - ry, Math.ceil(Math.abs(h)));
  if (rw < 4 || rh < 4) return;

  const block = Math.max(8, Math.round(Math.min(rw, rh) / 10));
  const sw = Math.max(1, Math.floor(rw / block));
  const sh = Math.max(1, Math.floor(rh / block));
  const tiny = document.createElement("canvas");
  tiny.width = sw;
  tiny.height = sh;
  const tctx = tiny.getContext("2d");
  if (!tctx) return;
  tctx.drawImage(baseCanvas, rx, ry, rw, rh, 0, 0, sw, sh);

  ctx.save();
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(tiny, 0, 0, sw, sh, rx, ry, rw, rh);
  ctx.restore();
}

export function CaptureOverlay() {
  const [session, setSession] = useState<CaptureSession | null>(null);
  const [imageUrl, setImageUrl] = useState<string>("");
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Region selection state (in CSS viewport coordinates)
  const [dragStart, setDragStart] = useState<{ x: number; y: number } | null>(null);
  const [dragCurr, setDragCurr] = useState<{ x: number; y: number } | null>(null);
  const [selectedRect, setSelectedRect] = useState<CaptureRect | null>(null);
  const [recordFormat, setRecordFormat] = useState<RecordingFormat>("mp4");

  // Color picker live state
  const [loupe, setLoupe] = useState<{
    clientX: number;
    clientY: number;
    px: number;
    py: number;
    r: number;
    g: number;
    b: number;
  } | null>(null);

  // Markup editor state
  const [editingRect, setEditingRect] = useState<CaptureRect | null>(null);
  const [tool, setTool] = useState<MarkupTool>("arrow");
  const [color, setColor] = useState<string>(MARKUP_COLORS[0]);
  const [ops, setOps] = useState<MarkupOp[]>([]);
  const [redoStack, setRedoStack] = useState<MarkupOp[]>([]);
  const [draftOp, setDraftOp] = useState<MarkupOp | null>(null);
  const [pendingTextPt, setPendingTextPt] = useState<{ x: number; y: number } | null>(null);
  const [textInput, setTextInput] = useState("");

  const sourceCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const croppedBaseRef = useRef<HTMLCanvasElement | null>(null);
  const editorCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const loupeCanvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    let active = true;
    let objectUrl: string | null = null;
    void Promise.all([getCaptureSession(), getCaptureImage()])
      .then(([s, pngBuf]) => {
        if (!active) return;
        const blob = new Blob([pngBuf], { type: "image/png" });
        objectUrl = URL.createObjectURL(blob);
        setSession(s);
        setImageUrl(objectUrl);

        const img = new Image();
        img.onload = () => {
          if (!active) return;
          const c = document.createElement("canvas");
          c.width = s.width;
          c.height = s.height;
          const ctx = c.getContext("2d", { willReadFrequently: true });
          if (ctx) ctx.drawImage(img, 0, 0, s.width, s.height);
          sourceCanvasRef.current = c;

          if (s.mode === "fullscreen") {
            setEditingRect({ x: 0, y: 0, width: s.width, height: s.height });
          }
        };
        img.src = objectUrl;
      })
      .catch((e) => {
        if (active) setErrorMsg(String(e));
      });
    return () => {
      active = false;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, []);

  // Build cropped base canvas whenever entering markup editor.
  useEffect(() => {
    if (!editingRect || !sourceCanvasRef.current) return;
    const base = document.createElement("canvas");
    base.width = editingRect.width;
    base.height = editingRect.height;
    const bctx = base.getContext("2d");
    if (bctx) {
      bctx.drawImage(
        sourceCanvasRef.current,
        editingRect.x,
        editingRect.y,
        editingRect.width,
        editingRect.height,
        0,
        0,
        editingRect.width,
        editingRect.height
      );
    }
    croppedBaseRef.current = base;
  }, [editingRect]);

  // Repaint markup canvas whenever ops or draftOp change.
  const repaintEditor = useCallback(() => {
    const canvas = editorCanvasRef.current;
    const base = croppedBaseRef.current;
    if (!canvas || !base) return;
    if (canvas.width !== base.width || canvas.height !== base.height) {
      canvas.width = base.width;
      canvas.height = base.height;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(base, 0, 0);

    const strokeW = Math.max(3, Math.round(Math.min(canvas.width, canvas.height) / 220));
    const allOps = draftOp ? [...ops, draftOp] : ops;

    for (const op of allOps) {
      if (op.kind === "blur") {
        pixelateRegion(ctx, base, op.x, op.y, op.w, op.h);
      } else if (op.kind === "rect") {
        ctx.save();
        ctx.strokeStyle = op.color;
        ctx.lineWidth = strokeW;
        ctx.strokeRect(op.x, op.y, op.w, op.h);
        ctx.restore();
      } else if (op.kind === "arrow") {
        drawArrow(ctx, op.x1, op.y1, op.x2, op.y2, op.color, strokeW);
      } else if (op.kind === "pen" && op.points.length > 1) {
        ctx.save();
        ctx.strokeStyle = op.color;
        ctx.lineWidth = strokeW;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.beginPath();
        ctx.moveTo(op.points[0][0], op.points[0][1]);
        for (let i = 1; i < op.points.length; i++) {
          ctx.lineTo(op.points[i][0], op.points[i][1]);
        }
        ctx.stroke();
        ctx.restore();
      } else if (op.kind === "text") {
        ctx.save();
        const fontSize = Math.max(18, Math.round(strokeW * 6.5));
        ctx.font = `700 ${fontSize}px "Plus Jakarta Sans", system-ui, sans-serif`;
        ctx.lineWidth = Math.max(3, fontSize / 6);
        ctx.strokeStyle = "rgba(0,0,0,0.75)";
        ctx.strokeText(op.text, op.x, op.y);
        ctx.fillStyle = op.color;
        ctx.fillText(op.text, op.x, op.y);
        ctx.restore();
      }
    }
  }, [ops, draftOp]);

  useEffect(() => {
    repaintEditor();
  }, [repaintEditor, editingRect]);

  // Draw 11x11 magnified pixel loupe when in color picker mode.
  useEffect(() => {
    if (!loupe || !sourceCanvasRef.current || !loupeCanvasRef.current) return;
    const src = sourceCanvasRef.current;
    const dst = loupeCanvasRef.current;
    const ctx = dst.getContext("2d");
    if (!ctx) return;

    const cells = 11;
    const half = 5;
    const cellPx = dst.width / cells;
    ctx.imageSmoothingEnabled = false;
    ctx.fillStyle = "#08090c";
    ctx.fillRect(0, 0, dst.width, dst.height);
    ctx.drawImage(
      src,
      loupe.px - half,
      loupe.py - half,
      cells,
      cells,
      0,
      0,
      dst.width,
      dst.height
    );

    // Grid lines
    ctx.strokeStyle = "rgba(255,255,255,0.14)";
    ctx.lineWidth = 1;
    for (let i = 1; i < cells; i++) {
      const p = Math.round(i * cellPx) + 0.5;
      ctx.beginPath();
      ctx.moveTo(p, 0);
      ctx.lineTo(p, dst.height);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(0, p);
      ctx.lineTo(dst.width, p);
      ctx.stroke();
    }

    // Center active pixel reticle
    const cx = half * cellPx;
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 2;
    ctx.strokeRect(cx + 1, cx + 1, cellPx - 2, cellPx - 2);
  }, [loupe]);

  const toPhysicalRect = useCallback(
    (a: { x: number; y: number }, b: { x: number; y: number }): CaptureRect | null => {
      if (!session) return null;
      const sx = session.width / Math.max(1, window.innerWidth);
      const sy = session.height / Math.max(1, window.innerHeight);
      const x0 = Math.round(Math.min(a.x, b.x) * sx);
      const y0 = Math.round(Math.min(a.y, b.y) * sy);
      const x1 = Math.round(Math.max(a.x, b.x) * sx);
      const y1 = Math.round(Math.max(a.y, b.y) * sy);
      const w = x1 - x0;
      const h = y1 - y0;
      if (w < 8 || h < 8) return null;
      return { x: x0, y: y0, width: w, height: h };
    },
    [session]
  );

  // Global keyboard shortcuts (Escape cancel, Undo/Redo, Color picker R/H, QR Enter).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (pendingTextPt) {
          setPendingTextPt(null);
          setTextInput("");
          return;
        }
        void cancelCaptureOverlay();
      } else if (editingRect && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        setOps((prev) => {
          if (prev.length === 0) return prev;
          const popped = prev[prev.length - 1];
          setRedoStack((r) => [...r, popped]);
          return prev.slice(0, -1);
        });
      } else if (editingRect && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        setRedoStack((prev) => {
          if (prev.length === 0) return prev;
          const next = prev[prev.length - 1];
          setOps((o) => [...o, next]);
          return prev.slice(0, -1);
        });
      } else if (session?.mode === "color" && loupe) {
        const lower = e.key.toLowerCase();
        if (lower === "r") {
          void pickScreenColor(loupe.px, loupe.py, "rgb");
        } else if (lower === "h") {
          void pickScreenColor(loupe.px, loupe.py, "hsl");
        }
      } else if (session?.mode === "qr" && e.key === "Enter" && !busyLabel) {
        setBusyLabel("Scanning QR code...");
        void scanQrOnRegion(null).catch((err) => {
          setBusyLabel(null);
          setErrorMsg(String(err));
        });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [editingRect, pendingTextPt, session?.mode, loupe, busyLabel]);

  const exportMarkupPng = (): string | null => {
    const canvas = editorCanvasRef.current;
    if (!canvas) return null;
    return canvas.toDataURL("image/png");
  };

  if (!session) {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-black/85 text-white">
        {errorMsg ? (
          <div className="flex flex-col items-center gap-3 rounded-2xl border border-white/15 bg-[#12141a] px-6 py-4">
            <span className="text-sm text-rose-400">{errorMsg}</span>
            <button
              type="button"
              onClick={() => void cancelCaptureOverlay()}
              className="cursor-pointer rounded-lg bg-white/10 px-4 py-1.5 text-xs font-semibold hover:bg-white/20"
            >
              Close
            </button>
          </div>
        ) : (
          <Loader2 className="h-6 w-6 animate-spin text-sky-400" />
        )}
      </div>
    );
  }

  // ---------------------------------------------------------------------------
  // 1. Canvas Markup Editor (Area Screenshot or Full-Screen Screenshot)
  // ---------------------------------------------------------------------------
  if (editingRect) {
    const mapEditorPoint = (e: React.PointerEvent<HTMLCanvasElement>): { x: number; y: number } => {
      const rect = e.currentTarget.getBoundingClientRect();
      const sx = editingRect.width / Math.max(1, rect.width);
      const sy = editingRect.height / Math.max(1, rect.height);
      return {
        x: (e.clientX - rect.left) * sx,
        y: (e.clientY - rect.top) * sy,
      };
    };

    return (
      <div className="flex h-screen w-screen flex-col items-center justify-between bg-[#06070b]/95 p-5 text-white select-none">
        {/* Top Floating Markup Toolbar */}
        <div className="flex flex-wrap items-center gap-2 rounded-2xl border border-white/12 bg-[#11131a]/95 px-3 py-2 shadow-2xl backdrop-blur-md">
          <span className="font-mono-tabular pr-1 text-[11px] text-white/55">
            {editingRect.width} × {editingRect.height}
          </span>
          <div className="h-4 w-[1px] bg-white/12" />

          {(
            [
              { id: "arrow", label: "Arrow", Icon: ArrowUpRight },
              { id: "rect", label: "Box", Icon: Square },
              { id: "pen", label: "Pen", Icon: Pen },
              { id: "blur", label: "Blur", Icon: EyeOff },
              { id: "text", label: "Text", Icon: Type },
            ] as const
          ).map(({ id, label, Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => setTool(id)}
              className={`flex cursor-pointer items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-semibold transition-colors ${
                tool === id
                  ? "bg-white text-black"
                  : "text-white/75 hover:bg-white/10 hover:text-white"
              }`}
              title={label}
            >
              <Icon className="h-3.5 w-3.5" strokeWidth={2} />
              {label}
            </button>
          ))}

          <div className="h-4 w-[1px] bg-white/12" />

          <div className="flex items-center gap-1.5">
            {MARKUP_COLORS.map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => setColor(c)}
                className="h-5 w-5 cursor-pointer rounded-full transition-transform hover:scale-110"
                style={{
                  backgroundColor: c,
                  boxShadow: color === c ? "0 0 0 2px #11131a, 0 0 0 3.5px #38bdf8" : "none",
                }}
                aria-label={`Color ${c}`}
              />
            ))}
          </div>

          <div className="h-4 w-[1px] bg-white/12" />

          <button
            type="button"
            disabled={ops.length === 0}
            onClick={() => {
              const last = ops[ops.length - 1];
              if (!last) return;
              setRedoStack((r) => [...r, last]);
              setOps((prev) => prev.slice(0, -1));
            }}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:bg-white/10 disabled:opacity-30"
            title="Undo (Ctrl+Z)"
          >
            <Undo2 className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={redoStack.length === 0}
            onClick={() => {
              const next = redoStack[redoStack.length - 1];
              if (!next) return;
              setOps((prev) => [...prev, next]);
              setRedoStack((r) => r.slice(0, -1));
            }}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:bg-white/10 disabled:opacity-30"
            title="Redo (Ctrl+Y)"
          >
            <Redo2 className="h-3.5 w-3.5" />
          </button>

          <div className="h-4 w-[1px] bg-white/12" />

          <button
            type="button"
            disabled={busyLabel !== null}
            onClick={() => {
              const png = exportMarkupPng();
              if (!png) return;
              setBusyLabel("Copying...");
              void copyAnnotatedPng(png).catch((e) => {
                setBusyLabel(null);
                setErrorMsg(String(e));
              });
            }}
            className="flex cursor-pointer items-center gap-1.5 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-bold text-black transition-opacity hover:opacity-90 disabled:opacity-50"
          >
            <Copy className="h-3.5 w-3.5" />
            Copy
          </button>

          <button
            type="button"
            disabled={busyLabel !== null}
            onClick={() => {
              const png = exportMarkupPng();
              if (!png) return;
              setBusyLabel("Saving PNG...");
              void saveAnnotatedPng(png).catch((e) => {
                setBusyLabel(null);
                setErrorMsg(String(e));
              });
            }}
            className="flex cursor-pointer items-center gap-1.5 rounded-lg bg-white/10 px-3 py-1.5 text-xs font-semibold text-white hover:bg-white/18 disabled:opacity-50"
          >
            <Download className="h-3.5 w-3.5" />
            Save
          </button>

          <button
            type="button"
            disabled={busyLabel !== null}
            onClick={() => {
              const png = exportMarkupPng();
              if (!png) return;
              setBusyLabel("Sending to Shelf...");
              void sendAnnotatedPngToShelf(png).catch((e) => {
                setBusyLabel(null);
                setErrorMsg(String(e));
              });
            }}
            className="flex cursor-pointer items-center gap-1.5 rounded-lg bg-sky-500/20 px-3 py-1.5 text-xs font-semibold text-sky-300 hover:bg-sky-500/30 disabled:opacity-50"
          >
            <Inbox className="h-3.5 w-3.5" />
            Shelf
          </button>

          <button
            type="button"
            onClick={() => void cancelCaptureOverlay()}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-white/60 hover:bg-rose-500/20 hover:text-rose-300"
            title="Cancel (Esc)"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Center Canvas Workspace */}
        <div className="relative flex min-h-0 flex-1 items-center justify-center py-4">
          <canvas
            ref={editorCanvasRef}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture(e.pointerId);
              const pt = mapEditorPoint(e);
              if (tool === "text") {
                setPendingTextPt(pt);
                setTextInput("");
                return;
              }
              if (tool === "arrow") {
                setDraftOp({ kind: "arrow", color, x1: pt.x, y1: pt.y, x2: pt.x, y2: pt.y });
              } else if (tool === "rect") {
                setDraftOp({ kind: "rect", color, x: pt.x, y: pt.y, w: 0, h: 0 });
              } else if (tool === "blur") {
                setDraftOp({ kind: "blur", x: pt.x, y: pt.y, w: 0, h: 0 });
              } else if (tool === "pen") {
                setDraftOp({ kind: "pen", color, points: [[pt.x, pt.y]] });
              }
            }}
            onPointerMove={(e) => {
              if (!draftOp) return;
              const pt = mapEditorPoint(e);
              if (draftOp.kind === "arrow") {
                setDraftOp({ ...draftOp, x2: pt.x, y2: pt.y });
              } else if (draftOp.kind === "rect" || draftOp.kind === "blur") {
                setDraftOp({ ...draftOp, w: pt.x - draftOp.x, h: pt.y - draftOp.y });
              } else if (draftOp.kind === "pen") {
                setDraftOp({ ...draftOp, points: [...draftOp.points, [pt.x, pt.y]] });
              }
            }}
            onPointerUp={() => {
              if (!draftOp) return;
              setOps((prev) => [...prev, draftOp]);
              setRedoStack([]);
              setDraftOp(null);
            }}
            className="max-h-[78vh] max-w-[92vw] cursor-crosshair rounded-xl border border-white/15 shadow-2xl"
          />

          {pendingTextPt && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (textInput.trim()) {
                  setOps((prev) => [
                    ...prev,
                    {
                      kind: "text",
                      color,
                      x: pendingTextPt.x,
                      y: pendingTextPt.y,
                      text: textInput.trim(),
                    },
                  ]);
                  setRedoStack([]);
                }
                setPendingTextPt(null);
                setTextInput("");
              }}
              className="absolute bottom-6 left-1/2 flex -translate-x-1/2 items-center gap-2 rounded-xl border border-white/15 bg-[#12141c] px-3 py-2 shadow-2xl"
            >
              <input
                type="text"
                autoFocus
                value={textInput}
                onChange={(e) => setTextInput(e.target.value)}
                placeholder="Type callout label and press Enter..."
                className="w-64 bg-transparent text-xs text-white outline-none placeholder:text-white/40"
              />
              <button
                type="submit"
                className="cursor-pointer rounded-lg bg-emerald-500 px-2.5 py-1 text-xs font-bold text-black"
              >
                <Check className="h-3.5 w-3.5" />
              </button>
            </form>
          )}
        </div>

        <div className="text-[11px] text-white/45">
          {busyLabel ?? errorMsg ?? "Drag to annotate · Blur redacts sensitive info · Esc to cancel"}
        </div>
      </div>
    );
  }

  // ---------------------------------------------------------------------------
  // 2. Magnified Screen Color Picker Loupe
  // ---------------------------------------------------------------------------
  if (session.mode === "color") {
    const hex = loupe ? rgbToHex(loupe.r, loupe.g, loupe.b) : "#000000";
    const rgbStr = loupe ? `rgb(${loupe.r}, ${loupe.g}, ${loupe.b})` : "rgb(0, 0, 0)";
    const hslStr = loupe ? rgbToHsl(loupe.r, loupe.g, loupe.b) : "hsl(0, 0%, 0%)";

    const loupeLeft = loupe
      ? loupe.clientX + 200 > window.innerWidth
        ? loupe.clientX - 186
        : loupe.clientX + 24
      : 40;
    const loupeTop = loupe
      ? loupe.clientY + 210 > window.innerHeight
        ? loupe.clientY - 200
        : loupe.clientY + 24
      : 40;

    return (
      <div
        className="relative h-screen w-screen cursor-crosshair overflow-hidden select-none"
        onPointerMove={(e) => {
          const src = sourceCanvasRef.current;
          if (!src) return;
          const px = Math.min(
            session.width - 1,
            Math.max(0, Math.floor((e.clientX / Math.max(1, window.innerWidth)) * session.width))
          );
          const py = Math.min(
            session.height - 1,
            Math.max(0, Math.floor((e.clientY / Math.max(1, window.innerHeight)) * session.height))
          );
          const ctx = src.getContext("2d", { willReadFrequently: true });
          const data = ctx?.getImageData(px, py, 1, 1).data;
          if (!data) return;
          setLoupe({
            clientX: e.clientX,
            clientY: e.clientY,
            px,
            py,
            r: data[0],
            g: data[1],
            b: data[2],
          });
        }}
        onClick={() => {
          if (!loupe) return;
          void pickScreenColor(loupe.px, loupe.py, "hex");
        }}
      >
        <img
          src={imageUrl}
          alt=""
          className="h-full w-full object-fill"
          draggable={false}
        />

        {/* Floating HUD Header */}
        <div
          onClick={(e) => e.stopPropagation()}
          className="fixed top-4 left-1/2 flex -translate-x-1/2 items-center gap-3 rounded-2xl border border-white/15 bg-[#0e1017]/92 px-4 py-2 text-xs text-white shadow-2xl backdrop-blur-md"
        >
          <Pipette className="h-3.5 w-3.5 text-sky-400" />
          <span className="font-semibold">Color Picker</span>
          <span className="text-white/55">Click = HEX · R = RGB · H = HSL · Esc = Cancel</span>
          {session.recentSwatches.length > 0 && (
            <div className="flex items-center gap-1 border-l border-white/15 pl-2.5">
              {session.recentSwatches.slice(0, 6).map((sw) => (
                <span
                  key={sw.id}
                  className="h-3.5 w-3.5 rounded-full border border-white/25"
                  style={{ backgroundColor: sw.hex }}
                  title={sw.hex}
                />
              ))}
            </div>
          )}
          <button
            type="button"
            onClick={() => void cancelCaptureOverlay()}
            className="cursor-pointer rounded-md p-1 text-white/60 hover:bg-white/10 hover:text-white"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        {/* Live 11x11 Magnified Circular Loupe */}
        {loupe && (
          <div
            className="pointer-events-none fixed flex flex-col items-center gap-2 rounded-2xl border border-white/20 bg-[#0b0d13]/95 p-2.5 shadow-2xl"
            style={{ left: loupeLeft, top: loupeTop }}
          >
            <canvas
              ref={loupeCanvasRef}
              width={132}
              height={132}
              className="h-[132px] w-[132px] rounded-full border-2 border-white/25"
            />
            <div className="flex w-full items-center gap-2">
              <span
                className="h-5 w-5 shrink-0 rounded-md border border-white/25"
                style={{ backgroundColor: hex }}
              />
              <div className="font-mono-tabular flex flex-col text-[10.5px] leading-tight text-white">
                <span className="font-bold">{hex}</span>
                <span className="text-white/60">{rgbStr}</span>
                <span className="text-white/50">{hslStr}</span>
              </div>
            </div>
          </div>
        )}
      </div>
    );
  }

  // ---------------------------------------------------------------------------
  // 3. Region Selector (Area / OCR / QR / Record Screen)
  // ---------------------------------------------------------------------------
  const boxLeft = dragStart && dragCurr ? Math.min(dragStart.x, dragCurr.x) : 0;
  const boxTop = dragStart && dragCurr ? Math.min(dragStart.y, dragCurr.y) : 0;
  const boxW = dragStart && dragCurr ? Math.abs(dragCurr.x - dragStart.x) : 0;
  const boxH = dragStart && dragCurr ? Math.abs(dragCurr.y - dragStart.y) : 0;
  const hasBox = boxW >= 6 && boxH >= 6;
  const physPreview = dragStart && dragCurr ? toPhysicalRect(dragStart, dragCurr) : selectedRect;

  const modeMeta = {
    area: { title: "Area Screenshot", hint: "Drag a region to capture & annotate", Icon: Square },
    ocr: { title: "Screen Text (OCR)", hint: "Drag over any text to copy it offline", Icon: ScanText },
    qr: { title: "QR Code Scanner", hint: "Drag over a QR code or press Enter for full screen", Icon: QrCode },
    recordRegion: {
      title: "Record Screen",
      hint: "Drag a region or click Full Monitor, then Start",
      Icon: Video,
    },
    fullscreen: { title: "Full Screen", hint: "", Icon: Square },
    color: { title: "Color Picker", hint: "", Icon: Pipette },
  }[session.mode];

  return (
    <div
      className="relative h-screen w-screen cursor-crosshair overflow-hidden select-none"
      onPointerDown={(e) => {
        if (busyLabel) return;
        setErrorMsg(null);
        setSelectedRect(null);
        setDragStart({ x: e.clientX, y: e.clientY });
        setDragCurr({ x: e.clientX, y: e.clientY });
      }}
      onPointerMove={(e) => {
        if (!dragStart) return;
        setDragCurr({ x: e.clientX, y: e.clientY });
      }}
      onPointerUp={(e) => {
        if (!dragStart) return;
        const end = { x: e.clientX, y: e.clientY };
        const phys = toPhysicalRect(dragStart, end);
        if (!phys) {
          setDragStart(null);
          setDragCurr(null);
          return;
        }

        if (session.mode === "area") {
          setEditingRect(phys);
        } else if (session.mode === "ocr") {
          setBusyLabel("Extracting text via Windows OCR...");
          void runOcrOnRegion(phys).catch((err) => {
            setBusyLabel(null);
            setErrorMsg(String(err));
          });
        } else if (session.mode === "qr") {
          setBusyLabel("Scanning QR code...");
          void scanQrOnRegion(phys).catch((err) => {
            setBusyLabel(null);
            setErrorMsg(String(err));
          });
        } else if (session.mode === "recordRegion") {
          setSelectedRect(phys);
        }
      }}
    >
      <img
        src={imageUrl}
        alt=""
        className="h-full w-full object-fill"
        draggable={false}
      />

      {/* Dark scrim outside selection */}
      <div
        className="pointer-events-none fixed inset-0 bg-black/50"
        style={
          hasBox
            ? {
                clipPath: `polygon(0% 0%, 0% 100%, ${boxLeft}px 100%, ${boxLeft}px ${boxTop}px, ${
                  boxLeft + boxW
                }px ${boxTop}px, ${boxLeft + boxW}px ${boxTop + boxH}px, ${boxLeft}px ${
                  boxTop + boxH
                }px, ${boxLeft}px 100%, 100% 100%, 100% 0%)`,
              }
            : undefined
        }
      />

      {/* Selection marquee */}
      {hasBox && (
        <div
          className="pointer-events-none fixed border-[1.5px] border-sky-400 shadow-[0_0_0_1px_rgba(0,0,0,0.6)]"
          style={{ left: boxLeft, top: boxTop, width: boxW, height: boxH }}
        >
          {physPreview && (
            <span className="font-mono-tabular absolute -top-7 left-0 rounded-md bg-[#0d1017]/92 px-2 py-0.5 text-[11px] font-semibold text-white shadow">
              {physPreview.width} × {physPreview.height}
            </span>
          )}
        </div>
      )}

      {/* Top HUD Bar */}
      <div
        onPointerDown={(e) => e.stopPropagation()}
        className="fixed top-4 left-1/2 flex -translate-x-1/2 items-center gap-3 rounded-2xl border border-white/15 bg-[#0e1017]/94 px-4 py-2 text-xs text-white shadow-2xl backdrop-blur-md"
      >
        <modeMeta.Icon className="h-3.5 w-3.5 text-sky-400" />
        <span className="font-semibold">{modeMeta.title}</span>
        <span className="text-white/55">{busyLabel ?? errorMsg ?? modeMeta.hint}</span>

        {session.mode === "qr" && (
          <button
            type="button"
            disabled={busyLabel !== null}
            onClick={() => {
              setBusyLabel("Scanning full screen...");
              void scanQrOnRegion(null).catch((err) => {
                setBusyLabel(null);
                setErrorMsg(String(err));
              });
            }}
            className="cursor-pointer rounded-lg bg-sky-500/20 px-2.5 py-1 text-[11px] font-semibold text-sky-300 hover:bg-sky-500/30"
          >
            Scan Full Screen
          </button>
        )}

        {session.mode === "recordRegion" && (
          <>
            <div className="flex items-center rounded-lg border border-white/12 bg-black/40 p-0.5">
              {(["mp4", "gif"] as const).map((fmt) => (
                <button
                  key={fmt}
                  type="button"
                  onClick={() => setRecordFormat(fmt)}
                  className={`cursor-pointer rounded-md px-2 py-0.5 text-[11px] font-bold uppercase ${
                    recordFormat === fmt ? "bg-rose-500 text-white" : "text-white/60"
                  }`}
                >
                  {fmt}
                </button>
              ))}
            </div>
            <button
              type="button"
              onClick={() => {
                void startScreenRecording(selectedRect, recordFormat).catch((err) =>
                  setErrorMsg(String(err))
                );
              }}
              className="cursor-pointer rounded-lg bg-rose-500 px-3 py-1 text-[11px] font-bold text-white hover:bg-rose-400"
            >
              {selectedRect ? "Start Region Rec" : "Record Full Monitor"}
            </button>
          </>
        )}

        <button
          type="button"
          onClick={() => void cancelCaptureOverlay()}
          className="cursor-pointer rounded-md p-1 text-white/60 hover:bg-white/10 hover:text-white"
          title="Cancel (Esc)"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
