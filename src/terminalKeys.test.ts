import { describe, expect, it } from "vitest";
import { isPasteKey } from "./terminalKeys";

const key = (key: string, mods: { ctrl?: boolean; alt?: boolean; meta?: boolean } = {}) => ({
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
