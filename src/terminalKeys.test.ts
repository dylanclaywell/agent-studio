import { describe, expect, it } from "vitest";
import { isCopyKey, isPasteKey } from "./terminalKeys";

const key = (key: string, mods: { ctrl?: boolean; alt?: boolean; meta?: boolean } = {}, type = "keydown") => ({
  type,
  key,
  ctrlKey: !!mods.ctrl,
  altKey: !!mods.alt,
  metaKey: !!mods.meta,
});

describe("isPasteKey", () => {
  it("is Ctrl+V, with or without Shift", () => {
    expect(isPasteKey(key("v", { ctrl: true }))).toBe(true);
    expect(isPasteKey(key("V", { ctrl: true }))).toBe(true);
  });

  it("leaves other keys to the terminal", () => {
    expect(isPasteKey(key("v"))).toBe(false);
    expect(isPasteKey(key("c", { ctrl: true }))).toBe(false);
    expect(isPasteKey(key("v", { ctrl: true, alt: true }))).toBe(false);
    expect(isPasteKey(key("v", { alt: true }))).toBe(false);
  });
});

describe("isCopyKey", () => {
  it("is Ctrl+C, with or without Shift, while text is selected", () => {
    expect(isCopyKey(key("c", { ctrl: true }), true)).toBe(true);
    expect(isCopyKey(key("C", { ctrl: true }), true)).toBe(true);
  });

  it("leaves Ctrl+C to interrupt when nothing is selected", () => {
    expect(isCopyKey(key("c", { ctrl: true }), false)).toBe(false);
  });

  it("copies once, on the key going down", () => {
    expect(isCopyKey(key("c", { ctrl: true }, "keyup"), true)).toBe(false);
    expect(isCopyKey(key("c", { ctrl: true }, "keypress"), true)).toBe(false);
  });

  it("leaves other keys to the terminal", () => {
    expect(isCopyKey(key("c"), true)).toBe(false);
    expect(isCopyKey(key("c", { ctrl: true, alt: true }), true)).toBe(false);
    expect(isCopyKey(key("v", { ctrl: true }), true)).toBe(false);
  });
});
