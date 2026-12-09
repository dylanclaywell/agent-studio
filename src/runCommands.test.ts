import { describe, expect, it } from "vitest";
import { blankCommand, moved, relativeFolder, runButtonTitle, withoutBlankRows } from "./runCommands";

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
      "Start in Windows Terminal, one tab each, in the worktree:\nAPI: dotnet watch run (in src/Server)\nClient: pnpm dev",
    );
    expect(runButtonTitle([], "checkout")).toMatch(/^No run commands yet/);
  });
});
