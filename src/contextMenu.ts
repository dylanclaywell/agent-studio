/** A size or a point, in CSS pixels. */
export interface Box {
  width: number;
  height: number;
}

const MARGIN = 4;

/**
 * Where a context menu opened at (`x`, `y`) goes: at the pointer, moved left or up just
 * enough to stay inside the window (and never off its top or left edge).
 */
export function menuPosition(x: number, y: number, menu: Box, view: Box): { left: number; top: number } {
  const left = Math.max(MARGIN, Math.min(x, view.width - menu.width - MARGIN));
  const top = Math.max(MARGIN, Math.min(y, view.height - menu.height - MARGIN));
  return { left, top };
}
