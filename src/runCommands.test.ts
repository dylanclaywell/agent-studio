import { describe, expect, it } from "vitest";
import {
  blankCommand,
  moved,
  relativeFolder,
  repoRuns,
  runButtonTitle,
  runFailed,
  runningNames,
  runStatusLabel,
  runTabs,
  withoutBlankRows,
} from "./runCommands";
import type { Session } from "./types";

const api = { name: "API", folder: "src/Server", command: "dotnet watch run" };
const client = { name: "Client", folder: "", command: "pnpm dev" };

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

  it("list what Run will start in its tooltip", () => {
    expect(runButtonTitle([api, client], "worktree")).toBe(
      "Start in the worktree, each in its own tab below the agent:\nAPI: dotnet watch run (in src/Server)\nClient: pnpm dev",
    );
    expect(runButtonTitle([], "checkout")).toMatch(/^No run commands yet/);
  });

  it("list the repository's commands as tabs, then started ones since removed", () => {
    const running = { name: "API", status: "running" as const, code: null };
    const old = { name: "Docs", status: "exited" as const, code: 1 };
    expect(runTabs([api, client], [old, running])).toEqual([
      { name: "API", command: api, state: running },
      { name: "Client", command: client, state: null },
      { name: "Docs", command: null, state: old },
    ]);
    expect(runTabs([], [])).toEqual([]);
  });

  it("offer Stop all for the running tabs only, including ones since removed", () => {
    const running = (name: string) => ({ name, status: "running" as const, code: null });
    const stopped = { name: "Client", status: "stopped" as const, code: null };
    expect(runningNames(runTabs([api, client], [running("API"), stopped, running("Docs")]))).toEqual(["API", "Docs"]);
    expect(runningNames(runTabs([api, client], [stopped]))).toEqual([]);
    expect(runningNames(runTabs([api, client], []))).toEqual([]);
  });

  it("list the repository's running commands with the session running each", () => {
    const session = (id: string) => ({ id, branchName: id }) as Session;
    const [a, b, c] = [session("a"), session("b"), session("c")];
    const at = (name: string, status: "running" | "stopped" | "exited") => ({ name, status, code: null });
    const states = new Map([
      ["a", [at("API", "running"), at("Client", "stopped")]],
      ["b", [at("Client", "running"), at("API", "running")]],
      ["c", [at("API", "exited")]],
      ["other-repo", [at("API", "running")]],
    ]);
    expect(repoRuns([a, b, c], states)).toEqual([
      { session: a, name: "API" },
      { session: b, name: "Client" },
      { session: b, name: "API" },
    ]);
    expect(repoRuns([c], states)).toEqual([]);
    expect(repoRuns([a], new Map())).toEqual([]);
  });

  it("label a tab's status, and only a non-zero exit of its own as a failure", () => {
    const at = (status: "running" | "stopped" | "exited", code: number | null = null) => ({ name: "x", status, code });
    expect(runStatusLabel(null)).toBe("Not started");
    expect(runStatusLabel(at("running"))).toBe("Running");
    expect(runStatusLabel(at("stopped"))).toBe("Stopped");
    expect(runStatusLabel(at("exited", 3))).toBe("Exited (code 3)");
    expect(runStatusLabel(at("exited"))).toBe("Exited");
    expect(runFailed(at("exited", 3))).toBe(true);
    expect(runFailed(at("exited"))).toBe(true);
    expect(runFailed(at("exited", 0))).toBe(false);
    expect(runFailed(at("stopped"))).toBe(false);
    expect(runFailed(null)).toBe(false);
  });
});
