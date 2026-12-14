import { describe, expect, it } from "vitest";
import { sessionsBlockingRemoval } from "./repositories";
import type { Session } from "./types";

function session(id: string, repoId: string, kind: Session["kind"] = "feature"): Session {
  return {
    id,
    repoId,
    title: id,
    branchName: id,
    baseBranch: "main",
    worktreePath: `C:\\w\\${id}`,
    claudeSessionId: `c-${id}`,
    status: "IDLE",
    workingMode: "auto",
    currentMode: null,
    copiedFiles: [],
    assignedPort: null,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    costUsd: 0,
    conversationStarted: true,
    kind,
    taskId: null,
    firstMessage: null,
  };
}

describe("sessionsBlockingRemoval", () => {
  it("lists the repository's feature sessions by title, not its manager or other repositories'", () => {
    const sessions = [
      session("login", "a"),
      session("pm", "a", "pm"),
      session("Api", "a"),
      session("other", "b"),
    ];
    expect(sessionsBlockingRemoval(sessions, "a").map((s) => s.id)).toEqual(["Api", "login"]);
    expect(sessionsBlockingRemoval([session("pm", "a", "pm")], "a")).toEqual([]);
  });
});
