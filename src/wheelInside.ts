// Mouse-wheel scrolling inside a box that sits over a Monaco editor. Monaco listens for the
// wheel on the whole editor and scrolls the code, so a long comment thread or a full text box
// in an overlay widget never scrolls. The box keeps the wheel while something under the
// pointer can still scroll that way, and hands it back to the code once that reaches its end.

/** The parts of an element this looks at. */
export interface ScrollBox {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
  parentElement: ScrollBox | null;
}

/** Whether `el` lets its content scroll vertically, from its computed style. */
export type ScrollsY = (el: ScrollBox) => boolean;

const domScrollsY: ScrollsY = (el) => /auto|scroll/.test(getComputedStyle(el as unknown as Element).overflowY);

/**
 * Whether a wheel of `deltaY` over `target` would scroll something between it and
 * `container` (both included), rather than being at that thing's top or bottom already.
 */
export function scrollsInside(target: ScrollBox | null, container: ScrollBox, deltaY: number, scrollsY = domScrollsY) {
  if (deltaY === 0) return false;
  for (let el = target; el; el = el.parentElement) {
    if (el.scrollHeight > el.clientHeight + 1 && scrollsY(el)) {
      const room = deltaY < 0 ? el.scrollTop : el.scrollHeight - el.clientHeight - el.scrollTop;
      if (room > 1) return true;
    }
    if (el === container) break;
  }
  return false;
}

/** Keeps the wheel inside `node` while part of it can scroll, so Monaco doesn't take it. */
export function keepWheelInside(node: HTMLElement) {
  node.addEventListener("wheel", (e) => {
    if (scrollsInside(e.target as HTMLElement, node, e.deltaY)) e.stopPropagation();
  });
}
