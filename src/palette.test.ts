import { describe, expect, it } from "vitest";
import css from "./style.css?raw";
import { PALETTE, TERMINAL, studioTheme, terminalTheme } from "./palette";

/** The --ui-* colours of the `:root` and `.dark` blocks between style.css's palette markers,
 *  keyed as palette.ts names them (--ui-line-strong is lineStrong). */
function cssPalette() {
  const start = css.indexOf("/* palette:start */");
  const end = css.indexOf("/* palette:end */");
  expect(start, "palette markers in style.css").toBeGreaterThanOrEqual(0);
  expect(end).toBeGreaterThan(start);
  const region = css.slice(start, end);
  const blocks: Record<string, Record<string, string>> = {};
  for (const [, selector, body] of region.matchAll(/(:root|\.dark)\s*\{([^}]*)\}/g)) {
    const vars: Record<string, string> = {};
    for (const [, name, value] of body.matchAll(/--ui-([\w-]+):\s*([^;]+);/g)) {
      vars[name.replace(/-(\w)/g, (_, c: string) => c.toUpperCase())] = value.trim();
    }
    blocks[selector] = vars;
  }
  return blocks;
}

const terminalKeys = Object.keys(TERMINAL);

describe("palette", () => {
  it("mirrors style.css's light colours, and the terminal's", () => {
    expect(cssPalette()[":root"]).toEqual({ ...PALETTE.light, ...TERMINAL });
  });

  it("mirrors style.css's dark colours", () => {
    const dark = cssPalette()[".dark"];
    expect(dark).toEqual(PALETTE.dark);
    for (const key of terminalKeys) expect(dark).not.toHaveProperty(key);
  });

  it("holds only hex colours, so Monaco and xterm can take them", () => {
    const all = [...Object.values(PALETTE.light), ...Object.values(PALETTE.dark), ...Object.values(TERMINAL)];
    for (const value of all) expect(value).toMatch(/^#(?:[0-9a-f]{6}|[0-9a-f]{8})$/);
  });
});

describe("studioTheme", () => {
  it("puts the editor on the mode's pane surface, with the accent as focus", () => {
    for (const mode of ["light", "dark"] as const) {
      const theme = studioTheme(mode, "#123456");
      expect(theme.base).toBe(mode === "dark" ? "vs-dark" : "vs");
      expect(theme.colors["editor.background"]).toBe(PALETTE[mode].panel);
      expect(theme.colors["editorGutter.background"]).toBe(PALETTE[mode].panel);
      expect(theme.colors["diffEditor.insertedLineBackground"]).toBe(PALETTE[mode].diffAdd);
      expect(theme.colors["diffEditor.removedLineBackground"]).toBe(PALETTE[mode].diffDel);
      expect(theme.colors["focusBorder"]).toBe("#123456");
    }
  });

  it("uses only palette colours, apart from the accent and transparent", () => {
    for (const mode of ["light", "dark"] as const) {
      const allowed = new Set([...Object.values(PALETTE[mode]), "#123456", "#00000000"]);
      for (const [key, value] of Object.entries(studioTheme(mode, "#123456").colors)) {
        expect(allowed.has(value), `${mode} ${key}: ${value}`).toBe(true);
      }
    }
  });
});

describe("terminalTheme", () => {
  it("is the terminal's colours with the accent as the cursor", () => {
    expect(terminalTheme("#abcdef")).toEqual({
      background: TERMINAL.termBg,
      foreground: TERMINAL.termFg,
      cursor: "#abcdef",
      cursorAccent: TERMINAL.termBg,
      selectionBackground: TERMINAL.termSelection,
    });
  });
});
