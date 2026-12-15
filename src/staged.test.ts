import { beforeEach, describe, expect, it, vi } from "vitest";
import type { StagedSession } from "./types";

const listStaged = vi.fn();
vi.mock("./api", () => ({ api: { listStaged: () => listStaged() } }));
let changed: () => void = () => {};
const unlisten = vi.fn();
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_name: string, fn: () => void) => {
    changed = fn;
    return unlisten;
  },
}));

import { loadStaged, staged, stagedIn, startStaged } from "./staged";

const entry = (id: string, repoId = "r"): StagedSession => ({
  id,
  repoId,
  taskId: null,
  title: id,
  branchName: id,
  firstMessage: "m",
  createdAt: "",
});
const ids = () => staged.items.map((s) => s.id);

beforeEach(() => {
  vi.resetAllMocks();
  staged.items = [];
});

describe("staged sessions", () => {
  it("loads the list and loads it again on each change", async () => {
    listStaged.mockResolvedValueOnce([entry("a")]).mockResolvedValueOnce([entry("a"), entry("b")]);
    await startStaged();
    expect(ids()).toEqual(["a"]);
    changed();
    await vi.waitFor(() => expect(ids()).toEqual(["a", "b"]));
  });

  it("keeps the newest list when an older load finishes last", async () => {
    let finishOld: (items: StagedSession[]) => void = () => {};
    listStaged
      .mockReturnValueOnce(new Promise((r) => (finishOld = r)))
      .mockResolvedValueOnce([entry("new")]);
    const old = loadStaged();
    await loadStaged();
    finishOld([entry("old")]);
    await old;
    expect(ids()).toEqual(["new"]);
  });

  it("stops following when the first load fails", async () => {
    listStaged.mockRejectedValueOnce(new Error("no"));
    await expect(startStaged()).rejects.toThrow("no");
    expect(unlisten).toHaveBeenCalled();
  });

  it("picks one repository's, or all of them", () => {
    const items = [entry("a", "one"), entry("b", "two")];
    expect(stagedIn(items, "two").map((s) => s.id)).toEqual(["b"]);
    expect(stagedIn(items, null)).toEqual(items);
  });
});
