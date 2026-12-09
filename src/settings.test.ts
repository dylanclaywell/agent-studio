import { describe, expect, it } from "vitest";
import {
  ACCENTS,
  DEFAULT_SETTINGS,
  clampTerminalFontSize,
  loadSettings,
  resolveDark,
  saveSettings,
  terminalFontStack,
} from "./settings";

function memoryStorage(initial?: string) {
  const store = new Map<string, string>();
  if (initial !== undefined) store.set("agent-studio.settings", initial);
  return {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  };
}

describe("settings", () => {
  it("start from the defaults when nothing is saved", () => {
    expect(loadSettings(memoryStorage())).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(undefined)).toEqual(DEFAULT_SETTINGS);
  });

  it("are remembered", () => {
    const storage = memoryStorage();
    const chosen = {
      theme: "dark",
      accent: "teal",
      terminalFont: "JetBrains Mono",
      terminalFontSize: 15,
      uiScale: 1.25,
    } as const;
    saveSettings(chosen, storage);
    expect(loadSettings(storage)).toEqual(chosen);
  });

  it("fill in a setting saved before it existed", () => {
    expect(loadSettings(memoryStorage('{"theme":"dark"}'))).toEqual({
      ...DEFAULT_SETTINGS,
      theme: "dark",
    });
  });

  it("fall back to the default for a corrupt or unknown value", () => {
    expect(loadSettings(memoryStorage("not json"))).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(memoryStorage('"dark"'))).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(memoryStorage('{"theme":"sepia","accent":"plaid"}'))).toEqual(DEFAULT_SETTINGS);
    // Only the offered scales: an arbitrary zoom could make the app unusable.
    expect(loadSettings(memoryStorage('{"uiScale":7}'))).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(memoryStorage('{"uiScale":"1.1"}'))).toEqual(DEFAULT_SETTINGS);
    expect(
      loadSettings(memoryStorage('{"terminalFont":"  ","terminalFontSize":"big"}')),
    ).toEqual(DEFAULT_SETTINGS);
    // Not an inherited property passed off as an accent.
    expect(loadSettings(memoryStorage('{"accent":"toString"}'))).toEqual(DEFAULT_SETTINGS);
    const blocked = {
      getItem: () => {
        throw new Error("blocked");
      },
    };
    expect(loadSettings(blocked)).toEqual(DEFAULT_SETTINGS);
  });

  it("show dark when chosen, or when following a dark system", () => {
    expect(resolveDark("dark", false)).toBe(true);
    expect(resolveDark("light", true)).toBe(false);
    expect(resolveDark("system", true)).toBe(true);
    expect(resolveDark("system", false)).toBe(false);
  });
});

/** The WCAG contrast ratio between a #rrggbb colour and white. */
function contrastWithWhite(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05);
}

describe("accents", () => {
  // White text on an accent button stays readable: at least 3:1 at rest (the icon's
  // orange is 3.7) and WCAG's 4.5:1 for text on hover.
  it.each(Object.entries(ACCENTS))("%s is dark enough for white text", (_, { base, strong }) => {
    expect(contrastWithWhite(base)).toBeGreaterThanOrEqual(3);
    expect(contrastWithWhite(strong)).toBeGreaterThanOrEqual(4.5);
  });
});

describe("terminal font", () => {
  it("falls back to Windows' monospace fonts", () => {
    expect(terminalFontStack("Fira Code")).toBe('"Fira Code", Consolas, monospace');
    expect(terminalFontStack('  "Fira Code"  ')).toBe('"Fira Code", Consolas, monospace');
    expect(terminalFontStack("")).toBe("Consolas, monospace");
  });

  it("keeps its size whole and in range", () => {
    expect(clampTerminalFontSize(14)).toBe(14);
    expect(clampTerminalFontSize(14.6)).toBe(15);
    expect(clampTerminalFontSize(2)).toBe(9);
    expect(clampTerminalFontSize(99)).toBe(24);
    expect(clampTerminalFontSize(NaN)).toBe(DEFAULT_SETTINGS.terminalFontSize);
  });

  it("size is clamped when loaded", () => {
    expect(loadSettings(memoryStorage('{"terminalFontSize":99}')).terminalFontSize).toBe(24);
  });
});
