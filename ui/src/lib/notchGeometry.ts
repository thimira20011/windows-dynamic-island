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
