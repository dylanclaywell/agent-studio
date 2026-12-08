import { describe, expect, it } from "vitest";
import {
  epicTitle,
  excerpt,
  groupByEpic,
  groupByStatus,
  relativePath,
  saveGrouping,
  savedGrouping,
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
});
