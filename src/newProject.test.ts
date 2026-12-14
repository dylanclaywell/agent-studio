import { describe, expect, it } from "vitest";
import { defaultParent, projectPath } from "./newProject";
import type { Repository } from "./types";

function repo(path: string, createdAt: string): Repository {
  return {
    id: path,
    path,
    name: path,
    defaultBase: "main",
    worktreeRoot: null,
    defaultPermissionMode: null,
    claudeConfigDir: null,
    createdAt,
  };
}

describe("a new project's folder", () => {
  it("defaults to beside the repository added last", () => {
    const repos = [
      repo("C:\\code\\old", "2026-01-01 10:00:00"),
      repo("D:\\work\\newer", "2026-03-01 10:00:00"),
    ];
    expect(defaultParent(repos)).toBe("D:\\work");
    expect(defaultParent([repo("C:\\top", "2026-01-01")])).toBe("C:\\");
    expect(defaultParent([repo("/home/me/proj/", "2026-01-01")])).toBe("/home/me");
    expect(defaultParent([])).toBe("");
  });

  it("is the name inside the parent, with the parent's separator", () => {
    expect(projectPath("C:\\code", "app")).toBe("C:\\code\\app");
    expect(projectPath("C:\\", "app")).toBe("C:\\app");
    expect(projectPath("/home/me", "app")).toBe("/home/me/app");
  });
});
