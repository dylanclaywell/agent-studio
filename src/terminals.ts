// Each session's terminal (an xterm.js instance) lives here, not in the view, so leaving
// the terminal view and coming back keeps what it shows. Output from the backend arrives
// as events for any session, whichever view is open.

import { reactive, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { api } from "./api";
import { isCopyKey, isPasteKey } from "./terminalKeys";
import { accentColors, settings, terminalFontStack } from "./settings";

export interface SessionTerminal {
  term: Terminal;
  fit: FitAddon;
  /** The element xterm draws into; a view attaches it while it's showing. */
  element: HTMLDivElement;
  opened: boolean;
}

const terminals = new Map<string, SessionTerminal>();
/** Every terminal made by `newTerminal` (the agents' and the run commands'), for settings
 *  changes. */
const all = new Set<SessionTerminal>();

// The dark end of the app's palette (style.css), with the accent as the cursor. Terminals
// already open take a new accent too.
function terminalTheme() {
  return {
    background: "#15202c",
    foreground: "#e9edf2",
    cursor: accentColors.value.base,
    cursorAccent: "#15202c",
    selectionBackground: "#364457",
  };
}
watch(accentColors, () => {
  for (const t of all) t.term.options.theme = terminalTheme();
});
// A new font or size changes how many columns and rows fit, so the terminal showing is
// refitted (which tells its agent the new size); the others refit when next shown.
watch(
  () => [settings.terminalFont, settings.terminalFontSize] as const,
  ([font, size]) => {
    for (const t of all) {
      t.term.options.fontFamily = terminalFontStack(font);
      t.term.options.fontSize = size;
      if (t.opened && t.element.isConnected) t.fit.fit();
    }
  },
);

/** Sessions whose agent is running in a terminal. */
export const running = reactive(new Set<string>());

let listening: Promise<void> | null = null;

function startListening(): Promise<void> {
  listening ??= (async () => {
    await listen<{ sessionId: string; data: string }>("terminal-output", (e) => {
      terminals.get(e.payload.sessionId)?.term.write(e.payload.data);
    });
    await listen<{ sessionId: string; code: number | null }>("terminal-exited", (e) => {
      const { sessionId, code } = e.payload;
      running.delete(sessionId);
      const ended = code === null ? "The agent exited." : `The agent exited (code ${code}).`;
      terminals.get(sessionId)?.term.write(`\r\n\x1b[2m${ended}\x1b[0m\r\n`);
    });
  })();
  return listening;
}

/** A terminal in the app's theme and font, not yet attached to anything. Ctrl+V pastes,
 *  Ctrl+C copies what's selected (and interrupts when nothing is), and the webview's
 *  context menu stays off it. */
export function newTerminal(): SessionTerminal {
  const term = new Terminal({
    fontFamily: terminalFontStack(settings.terminalFont),
    fontSize: settings.terminalFontSize,
    cursorBlink: true,
    theme: terminalTheme(),
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  const element = document.createElement("div");
  element.style.width = "100%";
  element.style.height = "100%";
  // Ctrl+V pastes (the browser's paste reaches xterm); Ctrl+C with text selected copies
  // it and clears the selection, so the next Ctrl+C interrupts; and right-click doesn't
  // open the webview's context menu over the terminal.
  term.attachCustomKeyEventHandler((e) => {
    if (isPasteKey(e)) return false;
    if (isCopyKey(e, term.hasSelection())) {
      e.preventDefault();
      navigator.clipboard.writeText(term.getSelection()).catch(() => {});
      term.clearSelection();
      return false;
    }
    return true;
  });
  element.addEventListener("contextmenu", (e) => e.preventDefault());
  const t = { term, fit, element, opened: false };
  all.add(t);
  return t;
}

/** The session's terminal, created the first time it's asked for. */
export function sessionTerminal(sessionId: string): SessionTerminal {
  let t = terminals.get(sessionId);
  if (t) return t;
  t = newTerminal();
  const { term } = t;
  term.onData((data) => {
    if (running.has(sessionId)) api.writeTerminal(sessionId, data).catch(() => {});
  });
  term.onResize(({ cols, rows }) => {
    if (running.has(sessionId)) api.resizeTerminal(sessionId, cols, rows).catch(() => {});
  });
  terminals.set(sessionId, t);
  return t;
}

/** Starts the session's agent in its terminal, sized to fit what's showing. */
export async function startTerminal(sessionId: string): Promise<void> {
  const t = sessionTerminal(sessionId);
  await startListening();
  // A resumed agent redraws its conversation, so the last run's output goes.
  t.term.reset();
  t.fit.fit();
  // Marked first: xterm answers the agent's startup queries through onData, which only
  // passes input on for running sessions.
  running.add(sessionId);
  try {
    await api.openTerminal(sessionId, t.term.cols, t.term.rows);
  } catch (e) {
    running.delete(sessionId);
    throw e;
  }
}
