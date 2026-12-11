// The Run button, its panel (backlog #27) and the commands editor (backlog #22). The
// backend validates and stores the commands and runs them; these are the bits of UI
// logic worth testing on their own.
import type { RunCommand, RunState, Session } from "./types";

export function blankCommand(): RunCommand {
  return { name: "", folder: "", command: "" };
}

/** The list with the item at `index` moved one place up (-1) or down (+1); unchanged at
 *  either end. */
export function moved<T>(list: T[], index: number, by: -1 | 1): T[] {
  const to = index + by;
  if (index < 0 || index >= list.length || to < 0 || to >= list.length) return list;
  const next = [...list];
  [next[index], next[to]] = [next[to], next[index]];
  return next;
}

/** Rows the user left completely empty, which Save drops rather than refuses. */
export function withoutBlankRows(list: RunCommand[]): RunCommand[] {
  return list.filter((c) => c.name.trim() || c.folder.trim() || c.command.trim());
}

/** The Run button's tooltip: what it will start, or that there's nothing yet. */
export function runButtonTitle(commands: RunCommand[], folderName: string): string {
  if (!commands.length) return "No run commands yet: set them up with Run commands on the repository's page";
  const lines = commands.map((c) => `${c.name}: ${c.command}${c.folder ? ` (in ${c.folder})` : ""}`);
  return [`Start in the ${folderName}, each in its own tab below the agent:`, ...lines].join("\n");
}

/** One tab of the Run panel. */
export interface RunTab {
  name: string;
  /** Its definition, unless it has been removed from the repository since it started. */
  command: RunCommand | null;
  /** Null until it has been started. */
  state: RunState | null;
}

/** The Run panel's tabs: the repository's commands in their order, then any that were
 *  started and have since been removed from the repository. */
export function runTabs(commands: RunCommand[], states: RunState[]): RunTab[] {
  const tabs: RunTab[] = commands.map((c) => ({
    name: c.name,
    command: c,
    state: states.find((s) => s.name === c.name) ?? null,
  }));
  for (const s of states) {
    if (!commands.some((c) => c.name === s.name)) tabs.push({ name: s.name, command: null, state: s });
  }
  return tabs;
}

/** A tab's status, as shown beside its name. */
export function runStatusLabel(state: RunState | null): string {
  if (!state) return "Not started";
  if (state.status === "running") return "Running";
  if (state.status === "stopped") return "Stopped";
  return state.code === null ? "Exited" : `Exited (code ${state.code})`;
}

/** The names of the tabs whose command is running: what Stop all stops. */
export function runningNames(tabs: RunTab[]): string[] {
  return tabs.filter((t) => t.state?.status === "running").map((t) => t.name);
}

/** One running command on the repository's page: the command and the session running it. */
export interface RepoRun {
  session: Session;
  name: string;
}

/** The commands running in any of `sessions`, session by session in their order, each
 *  session's in the order it started them: what the repository's page lists and its
 *  Stop all stops. States of sessions not in the list (another repository's, or removed
 *  ones) are left out. */
export function repoRuns(sessions: Session[], states: ReadonlyMap<string, RunState[]>): RepoRun[] {
  return sessions.flatMap((session) =>
    (states.get(session.id) ?? []).filter((s) => s.status === "running").map((s) => ({ session, name: s.name })),
  );
}

/** Whether a tab's run ended badly: it exited on its own with a non-zero code. */
export function runFailed(state: RunState | null): boolean {
  return state?.status === "exited" && state.code !== 0;
}

/** A folder chosen with the picker, relative to the repository root ("" for the root
 *  itself, "/" separators), or null when it is outside the repository. Windows paths
 *  compare case-insensitively. */
export function relativeFolder(root: string, picked: string): string | null {
  const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "");
  const r = norm(root);
  const p = norm(picked);
  if (p.toLowerCase() === r.toLowerCase()) return "";
  if (!p.toLowerCase().startsWith(r.toLowerCase() + "/")) return null;
  return p.slice(r.length + 1);
}
