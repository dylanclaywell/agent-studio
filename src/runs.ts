// The sessions' run commands (backlog #27): where each stands, and a terminal per command
// that keeps its output while the view changes, as terminals.ts does for the agents.
// The backend runs them; output and status changes arrive as events for any session.
// A running command is known by its configuration and its name (backlog #45).

import { reactive, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { newTerminal, type SessionTerminal } from "./terminals";
import { runKey, runStatusLabel, sameRun, type RunKey } from "./runCommands";
import type { RunConfiguration, RunState } from "./types";

/** Each session's started commands, by session id. */
export const runStates = reactive(new Map<string, RunState[]>());

const terminals = new Map<string, SessionTerminal>();

/** Whether the Run panel shows its output or only its tabs. One choice for every
 *  session, kept while the app runs. */
export const runPanelExpanded = ref(true);

export function runState(sessionId: string, run: RunKey): RunState | null {
  return runStates.get(sessionId)?.find((s) => sameRun(s, run)) ?? null;
}

function isRunning(sessionId: string, run: RunKey): boolean {
  return runState(sessionId, run)?.status === "running";
}

function setState(sessionId: string, state: RunState) {
  const states = runStates.get(sessionId) ?? [];
  const at = states.findIndex((s) => sameRun(s, state));
  runStates.set(sessionId, at < 0 ? [...states, state] : states.map((s, i) => (i === at ? state : s)));
}

let listening: Promise<void> | null = null;

function startListening(): Promise<void> {
  listening ??= (async () => {
    await listen<RunKey & { sessionId: string; data: string }>("run-output", (e) => {
      runTerminal(e.payload.sessionId, e.payload).term.write(e.payload.data);
    });
    await listen<RunState & { sessionId: string }>("run-status", (e) => {
      const { sessionId, configuration, name, status, code } = e.payload;
      const state = { configuration, name, status, code };
      setState(sessionId, state);
      if (status !== "running") {
        const ended = `${runStatusLabel(state)}.`;
        runTerminal(sessionId, state).term.write(`\r\n\x1b[2m${ended}\x1b[0m\r\n`);
      }
    });
  })();
  return listening;
}

/** A command's terminal, created the first time it's asked for. Keystrokes reach the
 *  command while it runs (`dotnet watch` and Vite take some). */
export function runTerminal(sessionId: string, run: RunKey): SessionTerminal {
  const key = `${sessionId}\u001f${runKey(run)}`;
  let t = terminals.get(key);
  if (t) return t;
  // Only the key: `run` may be a whole event.
  const { configuration, name } = run;
  const own = { configuration, name };
  t = newTerminal();
  t.term.options.cursorBlink = false;
  t.term.onData((data) => {
    if (isRunning(sessionId, own)) api.writeRun(sessionId, configuration, name, data).catch(() => {});
  });
  t.term.onResize(({ cols, rows }) => {
    if (isRunning(sessionId, own)) api.resizeRun(sessionId, configuration, name, cols, rows).catch(() => {});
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
    const run = { configuration: configuration.name, name };
    if (!isRunning(sessionId, run)) runTerminal(sessionId, run).term.reset();
  }
  await api.startRuns(sessionId, configuration.name, cols, rows);
}

/** Stops the command if it's running and starts it again, showing only its new output. */
export async function restartRun(sessionId: string, run: RunKey, cols: number, rows: number): Promise<void> {
  await startListening();
  await api.stopRun(sessionId, run.configuration, run.name);
  runTerminal(sessionId, run).term.reset();
  await api.restartRun(sessionId, run.configuration, run.name, cols, rows);
}

export function stopRun(sessionId: string, run: RunKey): Promise<void> {
  return api.stopRun(sessionId, run.configuration, run.name);
}

/** Stops all of the session's running commands, and nothing of any other session. */
export function stopRuns(sessionId: string): Promise<void> {
  return api.stopRuns(sessionId);
}
