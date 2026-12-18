import { describe, expect, it } from "vitest";
import { MAX_MATCHES, isSearchShortcut, searchSessions } from "./sessionSearch";
import type { Repository, Session } from "./types";

const repos = [
  { id: "r1", name: "agent-studio", path: "C:/agent-studio" },
  { id: "r2", name: "drbacklog", path: "C:/drbacklog" },
] as Repository[];

function session(id: string, over: Partial<Session> = {}): Session {
  return {
    id,
    repoId: "r1",
    kind: "feature",
    title: "",
    branchName: `feat/${id}`,
    taskId: null,
    updatedAt: "2026-12-01T00:00:00Z",
    ...over,
  } as Session;
}

const names = (q: string, sessions: Session[]) => searchSessions(q, sessions, repos).map((m) => m.name);

describe("searchSessions", () => {
  it("offers nothing until something is typed", () => {
    expect(searchSessions("  ", [session("a")], repos)).toEqual([]);
  });

  it("matches the name, title, repository and task number, ignoring case", () => {
    const sessions = [
      session("theming", { title: "Modern rounded look", taskId: 51 }),
      session("merge", { repoId: "r2", taskId: 53 }),
    ];
    expect(names("THEM", sessions)).toEqual(["feat/theming"]);
    expect(names("rounded", sessions)).toEqual(["feat/theming"]);
    expect(names("drbacklog", sessions)).toEqual(["feat/merge"]);
    expect(names("#53", sessions)).toEqual(["feat/merge"]);
  });

  it("needs every word typed to match somewhere", () => {
    const sessions = [session("theming", { title: "Modern look" }), session("theme-docs")];
    expect(names("them modern", sessions)).toEqual(["feat/theming"]);
  });

  it("finds the project manager by name and says which repository it's in", () => {
    const [match] = searchSessions("project", [session("pm", { kind: "pm", repoId: "r2" })], repos);
    expect(match.name).toBe("Project manager");
    expect(match.repo).toBe("drbacklog");
  });

  it("puts an exact task number first, then names starting with the query, then the newest", () => {
    const sessions = [
      session("old-5", { updatedAt: "2026-12-01T00:00:00Z" }),
      session("new-5", { updatedAt: "2026-12-05T00:00:00Z" }),
      session("x", { taskId: 5, updatedAt: "2026-11-01T00:00:00Z" }),
      session("feat", { branchName: "5-fix", updatedAt: "2026-10-01T00:00:00Z" }),
    ];
    expect(names("5", sessions)).toEqual(["feat/x", "5-fix", "feat/new-5", "feat/old-5"]);
  });

  it("offers at most a handful", () => {
    const sessions = Array.from({ length: MAX_MATCHES + 3 }, (_, i) => session(`s${i}`));
    expect(searchSessions("feat", sessions, repos)).toHaveLength(MAX_MATCHES);
  });
});

describe("isSearchShortcut", () => {
  const key = (k: string, mods: Partial<KeyboardEvent> = {}) =>
    isSearchShortcut({ key: k, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods });

  it("is Ctrl+Shift+K, or Cmd+Shift+K", () => {
    expect(key("K", { ctrlKey: true, shiftKey: true })).toBe(true);
    expect(key("k", { metaKey: true, shiftKey: true })).toBe(true);
  });

  it("leaves Ctrl+K to Claude Code, and other combinations alone", () => {
    expect(key("k", { ctrlKey: true })).toBe(false);
    expect(key("K", { shiftKey: true })).toBe(false);
    expect(key("K", { ctrlKey: true, shiftKey: true, altKey: true })).toBe(false);
    expect(key("J", { ctrlKey: true, shiftKey: true })).toBe(false);
  });
});
