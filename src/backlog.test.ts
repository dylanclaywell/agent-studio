import { describe, expect, it } from "vitest";
import {
  epicTitle,
  excerpt,
  groupByEpic,
  groupByStatus,
  matchScore,
  relativePath,
  saveGrouping,
  saveSort,
  savedGrouping,
  savedSort,
  sortTasks,
  unresolvedReason,
} from "./backlog";
import type { BacklogTask } from "./types";

function task(id: number, status: string, epicId: number | null = null): BacklogTask {
  return {
    id,
    title: `Task ${id}`,
    description: "",
    status: status as BacklogTask["status"],
    created: "",
    resolution: null,
    priority: null,
    epicId,
  };
}

describe("backlog", () => {
  it("groups tasks by status in the file's order, To do first", () => {
    const groups = groupByStatus([task(3, "DONE"), task(1, "TODO"), task(2, "TODO"), task(4, "LATER")]);
    expect(groups.map((g) => [g.label, g.tasks.map((t) => t.id)])).toEqual([
      ["To do", [1, 2]],
      ["Done", [3]],
      ["Closed", []],
    ]);
  });

  it("names a task's epic, or its number when the epic is gone", () => {
    const epics = [{ id: 1, title: "Login", description: "" }];
    expect(epicTitle(epics, 1)).toBe("Login");
    expect(epicTitle(epics, 7)).toBe("Epic #7");
    expect(epicTitle(epics, null)).toBeNull();
  });

  it("shows a file relative to the repository when it's inside it", () => {
    expect(relativePath("C:/Code/app", "C:\\code\\App\\docs\\backlog.md")).toBe("docs/backlog.md");
    expect(relativePath("C:\\Code\\app\\", "C:\\Code\\app\\backlog.md")).toBe("backlog.md");
    expect(relativePath("C:/Code/app", "C:/Code/application/backlog.md")).toBe("C:/Code/application/backlog.md");
  });

  it("explains a backlog that can't be shown", () => {
    expect(unresolvedReason("C:/r", null)).toMatch(/Several backlog files/);
    expect(unresolvedReason("C:/r", "C:\\r\\backlog.md")).toBe("There's no backlog file at backlog.md.");
  });

  it("groups tasks by epic in the epics' order, To do first, with progress", () => {
    const epics = [
      { id: 2, title: "Search", description: "" },
      { id: 1, title: "Login", description: "" },
      { id: 3, title: "Empty", description: "" },
    ];
    const groups = groupByEpic(
      [task(1, "DONE", 1), task(2, "TODO", 1), task(3, "CLOSED", 1), task(4, "TODO", 2), task(5, "TODO"), task(6, "TODO", 9)],
      epics,
    );
    expect(groups.map((g) => [g.label, g.tasks.map((t) => t.id), g.done, g.total])).toEqual([
      ["Search", [4], 0, 1],
      ["Login", [2, 1, 3], 1, 2],
      ["No epic", [5, 6], 0, 2],
    ]);
  });

  it("takes a row's excerpt from the first line of prose", () => {
    expect(excerpt("## Goal\n\nLet users **sign in** with [GitHub](https://github.com).\nMore.")).toBe(
      "Let users sign in with GitHub.",
    );
    expect(excerpt("```\ncode\n```\n- [ ] first item")).toBe("first item");
    expect(excerpt("---\n> quoted")).toBe("quoted");
    expect(excerpt("")).toBe("");
    expect(excerpt("a".repeat(10), 5)).toBe("aaaa…");
  });

  it("remembers the grouping, by status when unknown or unreadable", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
    };
    expect(savedGrouping(storage)).toBe("status");
    saveGrouping("epic", storage);
    expect(savedGrouping(storage)).toBe("epic");
    expect(savedGrouping({ getItem: () => { throw new Error("blocked"); } })).toBe("status");
  });

  it("matches a search by number, title, fuzzy title, description or epic", () => {
    const t = { ...task(12, "TODO"), title: "Resizable backlog panel", description: "Drag handle on the edge." };
    expect(matchScore(t, "Layout", "")).toBe(0);
    expect(matchScore(t, null, "12")).not.toBeNull();
    expect(matchScore(t, null, "#12")).not.toBeNull();
    expect(matchScore(t, null, "1")).toBeNull();
    expect(matchScore(t, null, "BACKLOG")).not.toBeNull();
    expect(matchScore(t, null, "rszbl")).not.toBeNull();
    expect(matchScore(t, null, "handle")).not.toBeNull();
    expect(matchScore(t, "Layout", "layout")).not.toBeNull();
    // Every word must match.
    expect(matchScore(t, null, "panel nowhere")).toBeNull();
    // Letters strewn across the whole title aren't a match.
    expect(matchScore(t, null, "rzp")).toBeNull();
  });

  it("scores closer matches higher", () => {
    const t = { ...task(3, "TODO"), title: "Search the backlog", description: "" };
    const s = (q: string) => matchScore(t, null, q)!;
    expect(s("3")).toBeGreaterThan(s("search"));
    expect(s("back")).toBeGreaterThan(s("ack"));
    expect(s("ack")).toBeGreaterThan(s("bcklg"));
  });

  it("sorts tasks, keeping blanks last and ties in file order", () => {
    const tasks = [
      { ...task(3, "TODO"), title: "beta", priority: null, created: "" },
      { ...task(1, "TODO"), title: "Alpha", priority: "LOW" as const, created: "2026-01-02" },
      { ...task(2, "TODO"), title: "gamma", priority: "HIGH" as const, created: "2026-03-01" },
      { ...task(4, "TODO"), title: "alpha", priority: "LOW" as const, created: "2026-01-02" },
    ];
    const ids = (key: Parameters<typeof sortTasks>[1], reversed = false) =>
      sortTasks(tasks, key, reversed).map((t) => t.id);
    expect(ids("file")).toEqual([3, 1, 2, 4]);
    expect(ids("file", true)).toEqual([4, 2, 1, 3]);
    expect(ids("priority")).toEqual([2, 1, 4, 3]);
    expect(ids("priority", true)).toEqual([1, 4, 2, 3]);
    expect(ids("title")).toEqual([1, 4, 3, 2]);
    expect(ids("number")).toEqual([1, 2, 3, 4]);
    expect(ids("number", true)).toEqual([4, 3, 2, 1]);
    expect(ids("created")).toEqual([2, 1, 4, 3]);
    expect(ids("created", true)).toEqual([1, 4, 2, 3]);
    // The input isn't reordered.
    expect(tasks.map((t) => t.id)).toEqual([3, 1, 2, 4]);
  });

  it("remembers the sort, file order when unknown or unreadable", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
    };
    expect(savedSort(storage)).toEqual({ key: "file", reversed: false });
    saveSort({ key: "created", reversed: true }, storage);
    expect(savedSort(storage)).toEqual({ key: "created", reversed: true });
    expect(savedSort({ getItem: () => '{"key":"bogus"}' })).toEqual({ key: "file", reversed: false });
    expect(savedSort({ getItem: () => "not json" })).toEqual({ key: "file", reversed: false });
  });
});
