// Closing a dialog by clicking its backdrop. A click alone isn't enough: when the press
// starts inside the dialog (selecting text, say) and the release lands on the backdrop, the
// browser fires the click on their common ancestor, the backdrop itself. So the dialog
// closes only when the press began on the backdrop too.

/** The parts of a mouse event this looks at. */
export interface BackdropEvent {
  target: EventTarget | null;
  currentTarget: EventTarget | null;
}

export function backdropDismiss(close: () => void) {
  let pressedOnBackdrop = false;
  return {
    mousedown(e: BackdropEvent) {
      pressedOnBackdrop = e.target === e.currentTarget;
    },
    click(e: BackdropEvent) {
      const shouldClose = pressedOnBackdrop && e.target === e.currentTarget;
      pressedOnBackdrop = false;
      if (shouldClose) close();
    },
  };
}
