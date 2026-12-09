import { describe, expect, it, vi } from "vitest";
import { backdropDismiss } from "./backdropDismiss";

// Stand-ins for the backdrop element and an element inside the dialog.
const backdrop = {} as EventTarget;
const inside = {} as EventTarget;

const on = (target: EventTarget) => ({ target, currentTarget: backdrop });

describe("closing a dialog from its backdrop", () => {
  it("closes on a click on the backdrop", () => {
    const close = vi.fn();
    const d = backdropDismiss(close);
    d.mousedown(on(backdrop));
    d.click(on(backdrop));
    expect(close).toHaveBeenCalledOnce();
  });

  it("stays open when a drag starts inside the dialog and ends on the backdrop", () => {
    const close = vi.fn();
    const d = backdropDismiss(close);
    // The browser fires the click on the common ancestor: the backdrop.
    d.mousedown(on(inside));
    d.click(on(backdrop));
    expect(close).not.toHaveBeenCalled();
  });

  it("stays open when a press on the backdrop is released inside the dialog", () => {
    const close = vi.fn();
    const d = backdropDismiss(close);
    d.mousedown(on(backdrop));
    d.click(on(inside));
    expect(close).not.toHaveBeenCalled();
  });

  it("doesn't carry a backdrop press over to a later drag", () => {
    const close = vi.fn();
    const d = backdropDismiss(close);
    d.mousedown(on(backdrop));
    d.click(on(inside));
    d.click(on(backdrop)); // a click with no press of its own
    expect(close).not.toHaveBeenCalled();
  });
});
