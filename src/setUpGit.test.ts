import { describe, expect, it } from "vitest";
import { listEntries, needsSetUp } from "./setUpGit";

describe("setting git up in a picked folder", () => {
  it("is needed for anything but a repository with a commit", () => {
    expect(needsSetUp({ path: "C:/p", kind: "ready", entries: [] })).toBe(false);
    expect(needsSetUp({ path: "C:/p", kind: "noCommits", entries: [] })).toBe(true);
    expect(needsSetUp({ path: "C:/p", kind: "notGit", entries: [] })).toBe(true);
  });

  it("lists a few of the folder's entries and counts the rest", () => {
    expect(listEntries(["a", "b"])).toBe("a, b");
    expect(listEntries(["a", "b", "c", "d"], 2)).toBe("a, b and 2 more");
  });
});
