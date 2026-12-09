import { describe, expect, it } from "vitest";
import { clampWidth, savePanelWidth, savedPanelWidth, type PanelWidthSpec } from "./panelWidth";

const spec: PanelWidthSpec = { key: "test.width", default: 400, min: 200, max: 800 };

function memoryStorage() {
  const store = new Map<string, string>();
  return {
    store,
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  };
}

describe("panel widths", () => {
  it("clamp to the panel's range and round to whole pixels", () => {
    expect(clampWidth(100, spec)).toBe(200);
    expect(clampWidth(5000, spec)).toBe(800);
    expect(clampWidth(333.6, spec)).toBe(334);
    expect(clampWidth(NaN, spec)).toBe(400);
  });

  it("are remembered, clamped on save and on load", () => {
    const storage = memoryStorage();
    expect(savedPanelWidth(spec, storage)).toBe(400);
    savePanelWidth(spec, 650, storage);
    expect(savedPanelWidth(spec, storage)).toBe(650);
    savePanelWidth(spec, 9999, storage);
    expect(storage.store.get("test.width")).toBe("800");
    // A value saved under an older, wider range is clamped to today's.
    storage.store.set("test.width", "50");
    expect(savedPanelWidth(spec, storage)).toBe(200);
  });

  it("fall back to the default when missing, corrupt or unreadable", () => {
    const storage = memoryStorage();
    storage.store.set("test.width", "wide");
    expect(savedPanelWidth(spec, storage)).toBe(400);
    storage.store.set("test.width", "");
    expect(savedPanelWidth(spec, storage)).toBe(400);
    const blocked = {
      getItem: () => {
        throw new Error("blocked");
      },
    };
    expect(savedPanelWidth(spec, blocked)).toBe(400);
    expect(() =>
      savePanelWidth(spec, 500, {
        setItem: () => {
          throw new Error("blocked");
        },
      }),
    ).not.toThrow();
  });
});
