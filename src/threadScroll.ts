// Where each review thread was scrolled to. The diff draws its thread cards again whenever
// the comments change, and a new card starts at the top, so a reply arriving in one thread
// would throw every thread back to its start. Positions are recorded as the user scrolls
// (a card hidden with the code scrolled away reads 0, so reading them at redraw time
// would lose them) and put back on the new cards.

/** The parts of a scrolling element this reads and sets. */
export interface ScrollBox {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
}

/** Within this many pixels of the end counts as at the end. */
const BOTTOM_SLACK = 8;

export class ThreadScroll {
  private saved = new Map<string, { top: number; atBottom: boolean }>();

  /** Notes where `box` is scrolled to, for the thread `id`. */
  record(id: string, box: ScrollBox) {
    const atBottom = box.scrollHeight - box.clientHeight - box.scrollTop <= BOTTOM_SLACK;
    this.saved.set(id, { top: box.scrollTop, atBottom });
  }

  /**
   * Scrolls a new card for `id` to where the last one was: its end if that was at its end,
   * so a new reply comes into view, or else the same offset.
   */
  restore(id: string, box: ScrollBox) {
    const s = this.saved.get(id);
    if (!s) return;
    box.scrollTop = s.atBottom ? box.scrollHeight : s.top;
  }

  /** Forgets the threads not in `ids`. */
  keep(ids: Iterable<string>) {
    const live = new Set(ids);
    for (const id of this.saved.keys()) if (!live.has(id)) this.saved.delete(id);
  }
}
