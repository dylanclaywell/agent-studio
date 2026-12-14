import { describe, expect, it } from "vitest";
import { scrollsInside, type ScrollBox } from "./wheelInside";

const box = (parent: ScrollBox | null, scrollHeight: number, clientHeight: number, scrollTop = 0): ScrollBox => ({
  scrollTop,
  scrollHeight,
  clientHeight,
  parentElement: parent,
});
const scrolls = () => true;

describe("keeping the wheel inside a comment card", () => {
  it("keeps it while a long card can scroll down", () => {
    const card = box(null, 600, 360);
    const text = box(card, 20, 20);
    expect(scrollsInside(text, card, 100, scrolls)).toBe(true);
  });

  it("hands it to the code once the card is at the bottom", () => {
    const card = box(null, 600, 360, 240);
    expect(scrollsInside(card, card, 100, scrolls)).toBe(false);
    expect(scrollsInside(card, card, -100, scrolls)).toBe(true);
  });

  it("hands it to the code at the top when scrolling up", () => {
    const card = box(null, 600, 360, 0);
    expect(scrollsInside(card, card, -100, scrolls)).toBe(false);
  });

  it("hands it to the code when nothing in the card overflows", () => {
    const card = box(null, 200, 200);
    expect(scrollsInside(box(card, 20, 20), card, 100, scrolls)).toBe(false);
  });

  it("ignores an overflowing element whose overflow is hidden", () => {
    const card = box(null, 600, 360);
    expect(scrollsInside(card, card, 100, () => false)).toBe(false);
  });

  it("keeps it for a text box that can scroll inside a card that can't", () => {
    const card = box(null, 200, 200);
    const textarea = box(card, 300, 60, 0);
    expect(scrollsInside(textarea, card, 100, scrolls)).toBe(true);
  });

  it("doesn't look past the card", () => {
    const editor = box(null, 5000, 800, 100);
    const card = box(editor, 200, 200);
    expect(scrollsInside(card, card, 100, scrolls)).toBe(false);
  });

  it("leaves a sideways wheel to the code", () => {
    const card = box(null, 600, 360);
    expect(scrollsInside(card, card, 0, scrolls)).toBe(false);
  });
});
