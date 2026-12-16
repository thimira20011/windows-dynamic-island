import type { IslandShape } from "../types";

/**
 * Returns `true` for silhouettes that render concave top-bezel inverted shoulder fillets
 * extending beyond `bodyWidth` on both sides.
 */
export function shapeUsesShoulders(shape: IslandShape): boolean {
  return shape === "notch";
}

/**
 * Generates an SVG path for a top-bezel-attached Dynamic Island silhouette with
 * concave inverted shoulder fillets curving smoothly out of `y = 0` and rounded bottom corners.
 *
 * Total SVG width = `bodyWidth + shoulderRadius * 2`.
 * The inner usable body sits horizontally from `x = shoulderRadius` to `x = shoulderRadius + bodyWidth`.
 */
export function buildTopNotchPath(
  bodyWidth: number,
  height: number,
  shoulderRadius: number,
  bottomRadius: number
): string {
  const r = Math.max(0, Math.min(shoulderRadius, height * 0.45));
  const b = Math.max(0, Math.min(bottomRadius, bodyWidth * 0.45, height - r));
  const totalW = bodyWidth + r * 2;

  return [
    `M 0 0`,
    `Q ${r} 0 ${r} ${r}`,
    `L ${r} ${height - b}`,
    `Q ${r} ${height} ${r + b} ${height}`,
    `L ${totalW - r - b} ${height}`,
    `Q ${totalW - r} ${height} ${totalW - r} ${height - b}`,
    `L ${totalW - r} ${r}`,
    `Q ${totalW - r} 0 ${totalW} 0`,
    `Z`,
  ].join(" ");
}

/**
 * Pure zero-overhead SVG path builder for all 5 selectable Dynamic Island silhouettes.
 *
 * - `notch`: Classic flush top-bezel silhouette with concave inverted shoulders.
 * - `floatingPill`: Detached iPhone-style rounded capsule (`shoulderRadius = 0`).
 * - `flushCapsule`: Straight vertical drop from `y = 0` with circular rounded bottom corners.
 * - `chamfer`: Straight top drop with crisp 45-degree beveled HUD bottom corners.
 * - `squircle`: Continuous-curvature cubic-bezier superellipse flush silhouette.
 */
export function buildIslandPath(
  shape: IslandShape,
  bodyWidth: number,
  height: number,
  shoulderRadius: number,
  bottomRadius: number
): string {
  if (shape === "notch") {
    return buildTopNotchPath(bodyWidth, height, shoulderRadius, bottomRadius);
  }

  const w = Math.max(2, bodyWidth);
  const h = Math.max(2, height);

  if (shape === "floatingPill") {
    // 0.5px stroke-safe inset when tall enough so the 1px specular rim never clips at top/sides.
    const pad = h >= 8 ? 0.5 : 0;
    const x0 = pad;
    const y0 = pad;
    const x1 = w - pad;
    const y1 = h - pad;
    const iw = Math.max(1, x1 - x0);
    const ih = Math.max(1, y1 - y0);
    const r = Math.max(0, Math.min(bottomRadius * 1.08, ih * 0.5, iw * 0.5));
    if (r <= 0.1) {
      return `M ${x0} ${y0} L ${x1} ${y0} L ${x1} ${y1} L ${x0} ${y1} Z`;
    }
    return [
      `M ${x0 + r} ${y0}`,
      `L ${x1 - r} ${y0}`,
      `A ${r} ${r} 0 0 1 ${x1} ${y0 + r}`,
      `L ${x1} ${y1 - r}`,
      `A ${r} ${r} 0 0 1 ${x1 - r} ${y1}`,
      `L ${x0 + r} ${y1}`,
      `A ${r} ${r} 0 0 1 ${x0} ${y1 - r}`,
      `L ${x0} ${y0 + r}`,
      `A ${r} ${r} 0 0 1 ${x0 + r} ${y0}`,
      `Z`,
    ].join(" ");
  }

  if (shape === "flushCapsule") {
    const b = Math.max(0, Math.min(bottomRadius * 1.08, w * 0.45, h));
    if (b <= 0.1) {
      return `M 0 0 L 0 ${h} L ${w} ${h} L ${w} 0 Z`;
    }
    return [
      `M 0 0`,
      `L 0 ${h - b}`,
      `A ${b} ${b} 0 0 0 ${b} ${h}`,
      `L ${w - b} ${h}`,
      `A ${b} ${b} 0 0 0 ${w} ${h - b}`,
      `L ${w} 0`,
      `Z`,
    ].join(" ");
  }

  if (shape === "chamfer") {
    const c = Math.max(0, Math.min(bottomRadius * 0.72, h * 0.45, w * 0.25));
    return [
      `M 0 0`,
      `L 0 ${h - c}`,
      `L ${c} ${h}`,
      `L ${w - c} ${h}`,
      `L ${w} ${h - c}`,
      `L ${w} 0`,
      `Z`,
    ].join(" ");
  }

  // `squircle`: continuous-curvature superellipse bottom corners with crisp flat walls.
  const s = Math.max(0, Math.min(bottomRadius * 1.25, h * 0.88, w * 0.32));
  const ctrl = s * 0.18;
  return [
    `M 0 0`,
    `L 0 ${h - s}`,
    `C 0 ${h - ctrl} ${ctrl} ${h} ${s} ${h}`,
    `L ${w - s} ${h}`,
    `C ${w - ctrl} ${h} ${w} ${h - ctrl} ${w} ${h - s}`,
    `L ${w} 0`,
    `Z`,
  ].join(" ");
}
