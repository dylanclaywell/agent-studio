import { describe, expect, it } from "vitest";
import { menuPosition } from "./contextMenu";

const view = { width: 800, height: 600 };
const menu = { width: 160, height: 40 };

describe("menuPosition", () => {
  it("opens at the pointer when the menu fits", () => {
    expect(menuPosition(100, 200, menu, view)).toEqual({ left: 100, top: 200 });
  });

  it("moves left and up to stay inside the window", () => {
    expect(menuPosition(790, 590, menu, view)).toEqual({ left: 636, top: 556 });
  });

  it("keeps a menu bigger than the window on its top left", () => {
    expect(menuPosition(50, 50, { width: 900, height: 700 }, view)).toEqual({ left: 4, top: 4 });
  });
});
