import { describe, expect, it } from "vitest";
import { viewFor } from "./notificationTarget";
import type { Repository, Session } from "./types";

const session = (id: string, repoId: string, kind: Session["kind"] = "feature") =>
  ({ id, repoId, kind }) as Session;
const a = session("a", "r1");
const b = session("b", "r2");
const pm = session("pm", "r1", "pm");
const sessions = [a, b, pm];
const repos = [{ id: "r1" }, { id: "r2" }] as Repository[];

describe("what a notification click opens", () => {
  it("opens the session's terminal or review", () => {
    expect(viewFor({ view: "terminal", sessionId: "a" }, sessions, repos, "r1")).toEqual({
      show: "terminal",
      session: a,
      repoId: "r1",
    });
    expect(viewFor({ view: "review", sessionId: "a" }, sessions, repos, "r1").show).toBe("review");
  });

  it("selects the repository of a session in another one", () => {
    expect(viewFor({ view: "review", sessionId: "b" }, sessions, repos, "r1").repoId).toBe("r2");
  });

  it("keeps every repository showing for a session", () => {
    expect(viewFor({ view: "terminal", sessionId: "b" }, sessions, repos, null).repoId).toBeNull();
  });

  it("opens a project manager's terminal, as it has no review", () => {
    expect(viewFor({ view: "review", sessionId: "pm" }, sessions, repos, "r1").show).toBe("terminal");
  });

  it("selects the repository with the staged session", () => {
    const target = { view: "repository", repoId: "r2" } as const;
    expect(viewFor(target, sessions, repos, "r1")).toEqual({ show: "dashboard", repoId: "r2" });
    expect(viewFor(target, sessions, repos, null)).toEqual({ show: "dashboard", repoId: "r2" });
  });

  it("falls back to the dashboard when the session or repository is gone", () => {
    const dashboard = { show: "dashboard", repoId: "r1" };
    expect(viewFor({ view: "review", sessionId: "gone" }, sessions, repos, "r1")).toEqual(dashboard);
    expect(viewFor({ view: "repository", repoId: "gone" }, sessions, repos, "r1")).toEqual(dashboard);
  });
});
