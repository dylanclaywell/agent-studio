// The theme's colours for the parts of the app that take literal colours instead of CSS
// variables: Monaco's diff editor and xterm's terminal. A mirror of the --ui-* variables in
// style.css, which are the source of truth; palette.test.ts fails if the two disagree, so
// change a colour there and here together.

export interface ModeColors {
  canvas: string;
  panel: string;
  raised: string;
  overlay: string;
  hover: string;
  selected: string;
  line: string;
  lineStrong: string;
  fg: string;
  fg2: string;
  fg3: string;
  warn: string;
  info: string;
  danger: string;
  blocked: string;
  ok: string;
  run: string;
  diffAdd: string;
  diffAddStrong: string;
  diffDel: string;
  diffDelStrong: string;
}

export const PALETTE: { light: ModeColors; dark: ModeColors } = {
  light: {
    canvas: "#e6ebf1",
    panel: "#ffffff",
    raised: "#f3f6f9",
    overlay: "#ffffff",
    hover: "#15202c0d",
    selected: "#15202c14",
    line: "#15202c14",
    lineStrong: "#15202c29",
    fg: "#142030",
    fg2: "#4c5a6c",
    fg3: "#8492a3",
    warn: "#a76500",
    info: "#3d5bd9",
    danger: "#c62828",
    blocked: "#9a2fb8",
    ok: "#1a8a4f",
    run: "#2f6fd6",
    diffAdd: "#2ea05a1f",
    diffAddStrong: "#2ea05a47",
    diffDel: "#dc3c3c1a",
    diffDelStrong: "#dc3c3c3d",
  },
  dark: {
    canvas: "#0e1620",
    panel: "#141e2a",
    raised: "#1b2735",
    overlay: "#1e2b3a",
    hover: "#ffffff0d",
    selected: "#ffffff14",
    line: "#b4c8e114",
    lineStrong: "#b4c8e129",
    fg: "#e4e9f0",
    fg2: "#9eabbb",
    fg3: "#66768a",
    warn: "#f5b342",
    info: "#8fa8ff",
    danger: "#ff7a7a",
    blocked: "#e58cff",
    ok: "#4ed192",
    run: "#7fb6ff",
    diffAdd: "#2ea05a29",
    diffAddStrong: "#2ea05a57",
    diffDel: "#e6505024",
    diffDelStrong: "#e6505052",
  },
};

/** The terminal's colours: dark in both modes. */
export const TERMINAL = {
  termBg: "#141e2a",
  termFg: "#e4e9f0",
  termSelection: "#2c3d52",
};

/** A Monaco theme in the app's colours, over Monaco's own light or dark one. The review
 *  threads (threadCard.css) read the widget, input and text colours set here, so they sit in
 *  the editor in both modes. */
export function studioTheme(mode: "light" | "dark", accent: string) {
  const c = PALETTE[mode];
  return {
    base: mode === "dark" ? ("vs-dark" as const) : ("vs" as const),
    inherit: true,
    rules: [],
    colors: {
      "editor.background": c.panel,
      "editor.foreground": c.fg,
      "editorGutter.background": c.panel,
      "editor.lineHighlightBackground": c.hover,
      "editor.lineHighlightBorder": "#00000000",
      "editorLineNumber.foreground": c.fg3,
      "editorLineNumber.activeForeground": c.fg2,
      "editorWidget.background": c.overlay,
      "editorWidget.border": c.lineStrong,
      "editorHoverWidget.background": c.overlay,
      "editorHoverWidget.border": c.lineStrong,
      "descriptionForeground": c.fg2,
      "input.background": c.raised,
      "input.border": c.lineStrong,
      "input.placeholderForeground": c.fg3,
      "textLink.foreground": c.run,
      "editorWarning.foreground": c.warn,
      "diffEditor.insertedLineBackground": c.diffAdd,
      "diffEditor.insertedTextBackground": c.diffAddStrong,
      "diffEditor.removedLineBackground": c.diffDel,
      "diffEditor.removedTextBackground": c.diffDelStrong,
      "diffEditorGutter.insertedLineBackground": c.diffAdd,
      "diffEditorGutter.removedLineBackground": c.diffDel,
      "diffEditor.border": c.line,
      "diffEditor.unchangedRegionBackground": c.raised,
      "scrollbarSlider.background": c.selected,
      "scrollbarSlider.hoverBackground": c.lineStrong,
      "scrollbarSlider.activeBackground": c.lineStrong,
      "scrollbar.shadow": "#00000000",
      "focusBorder": accent,
    },
  };
}

/** The xterm theme, with the accent as the cursor. */
export function terminalTheme(accent: string) {
  return {
    background: TERMINAL.termBg,
    foreground: TERMINAL.termFg,
    cursor: accent,
    cursorAccent: TERMINAL.termBg,
    selectionBackground: TERMINAL.termSelection,
  };
}
