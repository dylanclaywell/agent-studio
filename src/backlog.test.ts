import { describe, expect, it } from "vitest";
import { epicTitle, groupByStatus, relativePath, unresolvedReason } from "./backlog";
import type { BacklogTask } from "./types";

function task(id: number, status: string): BacklogTask {
  return {
    id,
    title: `Task ${id}`,
    description: "",
    status: status as BacklogTask["status"],
    created: "",
    resolution: null,
    priority: null,
    epicId: null,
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
});
