import { describe, expect, it } from "vitest";
import {
  blankCommand,
  defaultConfiguration,
  moved,
  notRunning,
  nothingToRun,
  relativeFolder,
  repoRuns,
  runButtonTitle,
  runFailed,
  runKey,
  runLabel,
  runningTabs,
  runStatusLabel,
  runTabs,
  runTabTitle,
  sameRun,
  withDefaultCommands,
  withoutBlankRows,
} from "./runCommands";
import type { RunState, Session } from "./types";

const api = { name: "API", folder: "src/Server", command: "dotnet watch run" };
const client = { name: "Client", folder: "", command: "pnpm dev" };
const tests = { name: "Tests", folder: "web", command: "pnpm vitest" };
const dev = { name: "Dev", isDefault: true, commands: [api, client] };
const unit = { name: "Unit", isDefault: false, commands: [tests] };
/** A run's state: its configuration and name, and its status. */
function at(configuration: string, name: string, status: RunState["status"], code: number | null = null): RunState {
  return { configuration, name, status, code };
}

describe("run commands", () => {
  it("move one place up or down, and not past either end", () => {
    expect(moved([1, 2, 3], 1, -1)).toEqual([2, 1, 3]);
    expect(moved([1, 2, 3], 1, 1)).toEqual([1, 3, 2]);
    expect(moved([1, 2, 3], 0, -1)).toEqual([1, 2, 3]);
    expect(moved([1, 2, 3], 2, 1)).toEqual([1, 2, 3]);
  });

  it("drop only rows left completely empty", () => {
    const half = { ...blankCommand(), name: "Docs" };
    expect(withoutBlankRows([api, blankCommand(), { name: " ", folder: "", command: " " }, half])).toEqual([api, half]);
  });

  it("turn a picked folder into one relative to the repository root", () => {
    expect(relativeFolder("C:\\repo", "C:\\repo\\src\\Server")).toBe("src/Server");
    expect(relativeFolder("C:\\Repo\\", "c:\\repo\\src")).toBe("src");
    expect(relativeFolder("C:/repo", "C:/repo")).toBe("");
    expect(relativeFolder("C:\\repo", "C:\\repo-other\\src")).toBeNull();
    expect(relativeFolder("C:\\repo", "D:\\elsewhere")).toBeNull();
  });

  it("name the configuration Run will start and list its commands in its tooltip", () => {
    expect(runButtonTitle([unit, dev], "worktree")).toBe(
      "Start Dev in the worktree, each command in its own tab below the agent:\nAPI: dotnet watch run (in src/Server)\nClient: pnpm dev",
    );
    expect(runButtonTitle([], "checkout")).toMatch(/^No run commands yet/);
  });

  it("start the default configuration, or the first when none is marked", () => {
    expect(defaultConfiguration([unit, dev])).toBe(dev);
    expect(defaultConfiguration([unit, { ...dev, isDefault: false }])).toBe(unit);
    expect(defaultConfiguration([])).toBeNull();
  });

  it("say why Run has nothing to start, and never fall back to other commands", () => {
    expect(nothingToRun([dev, unit])).toBeNull();
    expect(nothingToRun([])).toMatch(/^No run commands yet: set them up with Run commands/);
    const empty = { name: "Dev", isDefault: true, commands: [] };
    expect(nothingToRun([empty, unit])).toBe(
      "The run configuration Dev has no commands yet: add them with Run commands on the repository's page",
    );
    expect(runButtonTitle([empty, unit], "worktree")).toBe(nothingToRun([empty, unit]));
  });

  it("put the dialog's commands in the default configuration, keeping its name and the others", () => {
    expect(withDefaultCommands([unit, dev], [client])).toEqual([unit, { ...dev, commands: [client] }]);
    expect(withDefaultCommands([dev], [])).toEqual([{ ...dev, commands: [] }]);
    expect(withDefaultCommands([], [api])).toEqual([{ name: "Dev", isDefault: true, commands: [api] }]);
    expect(withDefaultCommands([], [])).toEqual([]);
  });

  it("know a run by its configuration and its name", () => {
    expect(sameRun({ configuration: "Dev", name: "API" }, at("Dev", "API", "running"))).toBe(true);
    expect(sameRun({ configuration: "API only", name: "API" }, at("Dev", "API", "running"))).toBe(false);
    expect(runKey({ configuration: "Dev", name: "API" })).not.toBe(runKey({ configuration: "API only", name: "API" }));
    expect(runLabel({ configuration: "Dev", name: "API" })).toBe("API (Dev)");
  });

  it("list only started and starting commands as tabs, in the repository's order, then ones since removed", () => {
    const apiOnly = { name: "API only", isDefault: false, commands: [api] };
    const unitTests = at("Unit", "Tests", "exited", 1);
    const devApi = at("Dev", "API", "stopped");
    const old = at("Dev", "Docs", "running");
    const renamed = at("Old name", "Tests", "exited", 0);
    const tabs = runTabs([dev, unit, apiOnly], [unitTests, old, devApi, renamed], [{ configuration: "API only", name: "API" }]);
    expect(tabs).toEqual([
      { configuration: "Dev", name: "API", command: api, state: devApi },
      { configuration: "Unit", name: "Tests", command: tests, state: unitTests },
      { configuration: "API only", name: "API", command: api, state: null },
      { configuration: "Dev", name: "Docs", command: null, state: old },
      { configuration: "Old name", name: "Tests", command: null, state: renamed },
    ]);
    // Client was never started, so it has no tab.
    expect(tabs.some((t) => t.name === "Client")).toBe(false);
    expect(runTabs([dev], [])).toEqual([]);
  });

  it("give each tab a tooltip with its configuration, command, folder and status", () => {
    const [started, starting, removed] = runTabs(
      [dev],
      [at("Dev", "API", "exited", 3), at("Gone", "Docs", "stopped")],
      [{ configuration: "Dev", name: "Client" }],
    );
    expect(runTabTitle(started)).toBe("API, in the Dev run configuration\ndotnet watch run (in src/Server)\nExited (code 3)");
    expect(runTabTitle(starting)).toBe("Client, in the Dev run configuration\npnpm dev\nStarting…");
    expect(runTabTitle(removed)).toBe(
      "Docs, in the Gone run configuration\nNo longer one of the repository's run commands\nStopped",
    );
  });

  it("start what of a configuration isn't running, and nothing of another's", () => {
    const states = [at("Dev", "API", "running"), at("Dev", "Client", "exited", 1), at("Unit", "Tests", "running")];
    expect(notRunning(dev, states)).toEqual([{ configuration: "Dev", name: "Client" }]);
    expect(notRunning(unit, states)).toEqual([]);
    // The same name running in another configuration doesn't count.
    expect(notRunning({ name: "API only", isDefault: false, commands: [api] }, states)).toEqual([
      { configuration: "API only", name: "API" },
    ]);
    expect(notRunning(dev, [])).toEqual([
      { configuration: "Dev", name: "API" },
      { configuration: "Dev", name: "Client" },
    ]);
  });

  it("offer Stop all for the running tabs only, including ones since removed", () => {
    const tabs = runTabs([dev], [at("Dev", "API", "running"), at("Dev", "Client", "stopped"), at("Dev", "Docs", "running")]);
    expect(runningTabs(tabs).map(runLabel)).toEqual(["API (Dev)", "Docs (Dev)"]);
    expect(runningTabs(runTabs([dev], [at("Dev", "Client", "stopped")]))).toEqual([]);
    expect(runningTabs(runTabs([dev], []))).toEqual([]);
  });

  it("list the repository's running commands with the session running each", () => {
    const session = (id: string) => ({ id, branchName: id }) as Session;
    const [a, b, c] = [session("a"), session("b"), session("c")];
    const states = new Map([
      ["a", [at("Dev", "API", "running"), at("Dev", "Client", "stopped")]],
      ["b", [at("Dev", "Client", "running"), at("API only", "API", "running")]],
      ["c", [at("Dev", "API", "exited")]],
      ["other-repo", [at("Dev", "API", "running")]],
    ]);
    expect(repoRuns([a, b, c], states)).toEqual([
      { session: a, configuration: "Dev", name: "API" },
      { session: b, configuration: "Dev", name: "Client" },
      { session: b, configuration: "API only", name: "API" },
    ]);
    expect(repoRuns([c], states)).toEqual([]);
    expect(repoRuns([a], new Map())).toEqual([]);
  });

  it("label a tab's status, and only a non-zero exit of its own as a failure", () => {
    const state = (status: RunState["status"], code: number | null = null) => at("Dev", "x", status, code);
    expect(runStatusLabel(null)).toBe("Not started");
    expect(runStatusLabel(state("running"))).toBe("Running");
    expect(runStatusLabel(state("stopped"))).toBe("Stopped");
    expect(runStatusLabel(state("exited", 3))).toBe("Exited (code 3)");
    expect(runStatusLabel(state("exited"))).toBe("Exited");
    expect(runFailed(state("exited", 3))).toBe(true);
    expect(runFailed(state("exited"))).toBe(true);
    expect(runFailed(state("exited", 0))).toBe(false);
    expect(runFailed(state("stopped"))).toBe(false);
    expect(runFailed(null)).toBe(false);
  });
});
