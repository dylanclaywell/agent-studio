// The sessions' run commands (backlog #27): where each stands, and a terminal per command
// that keeps its output while the view changes, as terminals.ts does for the agents.
// The backend runs them; output and status changes arrive as events for any session.

import { reactive, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { newTerminal, type SessionTerminal } from "./terminals";
import { runStatusLabel } from "./runCommands";
import type { RunConfiguration, RunState } from "./types";

/** Each session's started commands, by session id. */
export const runStates = reactive(new Map<string, RunState[]>());

const terminals = new Map<string, SessionTerminal>();

/** Whether the Run panel shows its output or only its tabs. One choice for every
 *  session, kept while the app runs. */
export const runPanelExpanded = ref(true);

/** A command's id: the session and the command's name (which has no control characters). */
function runKey(sessionId: string, name: string): string {
  return `${sessionId}\u001f${name}`;
}

export function runState(sessionId: string, name: string): RunState | null {
  return runStates.get(sessionId)?.find((s) => s.name === name) ?? null;
}

function isRunning(sessionId: string, name: string): boolean {
  return runState(sessionId, name)?.status === "running";
}

function setState(sessionId: string, state: RunState) {
  const states = runStates.get(sessionId) ?? [];
  const at = states.findIndex((s) => s.name === state.name);
  runStates.set(sessionId, at < 0 ? [...states, state] : states.map((s, i) => (i === at ? state : s)));
}

let listening: Promise<void> | null = null;

function startListening(): Promise<void> {
  listening ??= (async () => {
    await listen<{ sessionId: string; name: string; data: string }>("run-output", (e) => {
      runTerminal(e.payload.sessionId, e.payload.name).term.write(e.payload.data);
    });
    await listen<RunState & { sessionId: string }>("run-status", (e) => {
      const { sessionId, name, status, code } = e.payload;
      setState(sessionId, { name, status, code });
      if (status !== "running") {
        const ended = `${runStatusLabel({ name, status, code })}.`;
        runTerminal(sessionId, name).term.write(`\r\n\x1b[2m${ended}\x1b[0m\r\n`);
      }
    });
  })();
  return listening;
}

/** A command's terminal, created the first time it's asked for. Keystrokes reach the
 *  command while it runs (`dotnet watch` and Vite take some). */
export function runTerminal(sessionId: string, name: string): SessionTerminal {
  const key = runKey(sessionId, name);
  let t = terminals.get(key);
  if (t) return t;
  t = newTerminal();
  t.term.options.cursorBlink = false;
  t.term.onData((data) => {
    if (isRunning(sessionId, name)) api.writeRun(sessionId, name, data).catch(() => {});
  });
  t.term.onResize(({ cols, rows }) => {
    if (isRunning(sessionId, name)) api.resizeRun(sessionId, name, cols, rows).catch(() => {});
  });
  terminals.set(key, t);
  return t;
}

/** Loads where the session's commands stand (they may have been started from another view). */
export async function loadRuns(sessionId: string): Promise<void> {
  await startListening();
  runStates.set(sessionId, await api.listRuns(sessionId));
}

/** Starts every command of `configuration` that isn't running, in terminals of `cols`
 *  x `rows`. A command started again shows only its new output. */
export async function startRuns(
  sessionId: string,
  configuration: RunConfiguration,
  cols: number,
  rows: number,
): Promise<void> {
  await startListening();
  for (const { name } of configuration.commands) {
    if (!isRunning(sessionId, name)) runTerminal(sessionId, name).term.reset();
  }
  await api.startRuns(sessionId, configuration.name, cols, rows);
}

/** Stops the command if it's running and starts it again, showing only its new output. */
export async function restartRun(sessionId: string, name: string, cols: number, rows: number): Promise<void> {
  await startListening();
  await api.stopRun(sessionId, name);
  runTerminal(sessionId, name).term.reset();
  await api.restartRun(sessionId, name, cols, rows);
}

export function stopRun(sessionId: string, name: string): Promise<void> {
  return api.stopRun(sessionId, name);
}

/** Stops all of the session's running commands, and nothing of any other session. */
export function stopRuns(sessionId: string): Promise<void> {
  return api.stopRuns(sessionId);
}
