// The Run button, its panel (backlog #27), the commands editor (backlog #22) and run
// configurations (backlog #45). The backend validates and stores the configurations and
// runs their commands; these are the bits of UI logic worth testing on their own.
import type { RunCommand, RunConfiguration, RunState, Session } from "./types";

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

/** The configuration Run starts: the one marked default, or the first. */
export function defaultConfiguration(configurations: RunConfiguration[]): RunConfiguration | null {
  return configurations.find((c) => c.isDefault) ?? configurations[0] ?? null;
}

/** Why starting `config` would start nothing, or null when it has commands. */
export function nothingToStart(config: RunConfiguration): string | null {
  if (config.commands.length) return null;
  return `The run configuration ${config.name} has no commands yet: add them with Run commands on the repository's page`;
}

/** Why Run would start nothing, or null when it has commands to start. Run never falls
 *  back to other commands than the default configuration's. */
export function nothingToRun(configurations: RunConfiguration[]): string | null {
  const config = defaultConfiguration(configurations);
  if (!config) return "No run commands yet: set them up with Run commands on the repository's page";
  return nothingToStart(config);
}

/** What starting `config` does: its commands, or why there's nothing to start. */
export function startTitle(config: RunConfiguration, folderName: string): string {
  const nothing = nothingToStart(config);
  if (nothing) return nothing;
  const lines = config.commands.map((c) => `${c.name}: ${c.command}${c.folder ? ` (in ${c.folder})` : ""}`);
  return [`Start ${config.name} in the ${folderName}, each command in its own tab below the agent:`, ...lines].join("\n");
}

/** The Run button's tooltip: the configuration it will start and its commands, or why
 *  there's nothing to start. */
export function runButtonTitle(configurations: RunConfiguration[], folderName: string): string {
  const config = defaultConfiguration(configurations);
  return config ? startTitle(config, folderName) : nothingToRun(configurations)!;
}

/** Whether Run gets a chevron with a menu of configurations: only when there is a choice. */
export function hasRunMenu(configurations: RunConfiguration[]): boolean {
  return configurations.length >= 2;
}

/** What the Run commands dialog edits: copies of the repository's configurations, the
 *  default marked on exactly one, or a "Dev" configuration with an empty row when there
 *  are none yet. */
export function draftConfigurations(configurations: RunConfiguration[]): RunConfiguration[] {
  if (!configurations.length) return [{ name: "Dev", isDefault: true, commands: [blankCommand()] }];
  const config = defaultConfiguration(configurations);
  return configurations.map((c) => ({ name: c.name, isDefault: c === config, commands: c.commands.map((r) => ({ ...r })) }));
}

/** The configurations with a new, unnamed one at the end, with an empty row; the default
 *  when it is the only one. */
export function withConfigurationAdded(configurations: RunConfiguration[]): RunConfiguration[] {
  return [...configurations, { name: "", isDefault: !configurations.length, commands: [blankCommand()] }];
}

/** The configurations with the one at `index` as the default. */
export function withDefault(configurations: RunConfiguration[], index: number): RunConfiguration[] {
  return configurations.map((c, i) => ({ ...c, isDefault: i === index }));
}

/** The configurations without the one at `index`. Removing the default makes the first
 *  remaining one the default. */
export function withoutConfiguration(configurations: RunConfiguration[], index: number): RunConfiguration[] {
  const rest = configurations.filter((_, i) => i !== index);
  return configurations[index]?.isDefault && rest.length ? withDefault(rest, 0) : rest;
}

/** What Save sends: empty command rows dropped, and configurations left with no name and
 *  no commands, passing the default on as removing them would. Empty but named
 *  configurations are kept. */
export function forSaving(configurations: RunConfiguration[]): RunConfiguration[] {
  let next = configurations.map((c) => ({ ...c, commands: withoutBlankRows(c.commands) }));
  for (let i = next.length - 1; i >= 0; i--) {
    if (!next[i].name.trim() && !next[i].commands.length) next = withoutConfiguration(next, i);
  }
  return next;
}

/** What a running command is known by: "API" in two configurations is two runs. */
export interface RunKey {
  configuration: string;
  name: string;
}

/** A run's key as one string, for maps and selections. Names have no control characters. */
export function runKey(run: RunKey): string {
  return `${run.configuration}\u001f${run.name}`;
}

export function sameRun(a: RunKey, b: RunKey): boolean {
  return a.configuration === b.configuration && a.name === b.name;
}

/** How a run is named in the Run panel and on the repository's page: "API (Dev)". */
export function runLabel(run: RunKey): string {
  return `${run.name} (${run.configuration})`;
}

/** One tab of the Run panel. */
export interface RunTab extends RunKey {
  /** Its definition, unless its configuration or itself has been renamed or removed since it started. */
  command: RunCommand | null;
  /** Null while it is being started. */
  state: RunState | null;
}

/** The Run panel's tabs: the commands started in the session, or being started
 *  (`starting`), in the repository's order, configuration by configuration; then any that
 *  were started and whose configuration or command has since been renamed or removed. */
export function runTabs(configurations: RunConfiguration[], states: RunState[], starting: RunKey[] = []): RunTab[] {
  const tabs: RunTab[] = [];
  for (const config of configurations) {
    for (const command of config.commands) {
      const run = { configuration: config.name, name: command.name };
      const state = states.find((s) => sameRun(s, run)) ?? null;
      if (state || starting.some((k) => sameRun(k, run))) tabs.push({ ...run, command, state });
    }
  }
  for (const s of states) {
    if (!tabs.some((t) => sameRun(t, s))) tabs.push({ configuration: s.configuration, name: s.name, command: null, state: s });
  }
  return tabs;
}

/** A tab's tooltip: the command, its configuration, what it runs and where, and its status. */
export function runTabTitle(tab: RunTab): string {
  const what = tab.command
    ? `${tab.command.command}${tab.command.folder ? ` (in ${tab.command.folder})` : ""}`
    : "No longer one of the repository's run commands";
  const status = tab.state ? runStatusLabel(tab.state) : "Starting…";
  return [`${tab.name}, in the ${tab.configuration} run configuration`, what, status].join("\n");
}

/** The commands of `configuration` that aren't running in the session: what starting it
 *  starts, the first of them selected. */
export function notRunning(configuration: RunConfiguration, states: RunState[]): RunKey[] {
  return configuration.commands
    .map((c) => ({ configuration: configuration.name, name: c.name }))
    .filter((run) => states.find((s) => sameRun(s, run))?.status !== "running");
}

/** A tab's status, as shown beside its name. */
export function runStatusLabel(state: RunState | null): string {
  if (!state) return "Not started";
  if (state.status === "running") return "Running";
  if (state.status === "stopped") return "Stopped";
  return state.code === null ? "Exited" : `Exited (code ${state.code})`;
}

/** The tabs whose command is running: what Stop all stops. */
export function runningTabs(tabs: RunTab[]): RunTab[] {
  return tabs.filter((t) => t.state?.status === "running");
}

/** One running command on the repository's page: the command and the session running it. */
export interface RepoRun extends RunKey {
  session: Session;
}

/** The commands running in any of `sessions`, session by session in their order, each
 *  session's in the order it started them: what the repository's page lists and its
 *  Stop all stops. States of sessions not in the list (another repository's, or removed
 *  ones) are left out. */
export function repoRuns(sessions: Session[], states: ReadonlyMap<string, RunState[]>): RepoRun[] {
  return sessions.flatMap((session) =>
    (states.get(session.id) ?? []).filter((s) => s.status === "running").map((s) => ({ session, configuration: s.configuration, name: s.name })),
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
