import { describe, expect, it } from "vitest";
import { syncSession } from "./sessionSync";
import type { Session } from "./types";

function session(id: string): Session {
  return {
    id,
    repoId: "r",
    title: "t",
    branchName: "b",
    baseBranch: "main",
    worktreePath: "C:\\wt",
    claudeSessionId: "c",
    status: "IDLE",
    workingMode: "auto",
    currentMode: null,
    copiedFiles: [],
    assignedPort: null,
    createdAt: "",
    updatedAt: "",
    costUsd: 0.5,
    conversationStarted: false,
    kind: "feature",
    taskId: null,
    firstMessage: null,
  };
}

describe("syncSession", () => {
  it("follows a renamed branch", () => {
    const list = [session("a")];
    syncSession(list, { name: "session-branch", sessionId: "a", branchName: "feat/y", title: "feat/y" });
    expect(list[0]).toMatchObject({ branchName: "feat/y", title: "feat/y" });
  });

  it("updates status and mode of the matching session", () => {
    const list = [session("a"), session("b")];
    syncSession(list, { name: "session-status", sessionId: "a", status: "RUNNING" });
    syncSession(list, { name: "session-mode", sessionId: "a", mode: "acceptEdits" });

    expect(list[0]).toMatchObject({
      status: "RUNNING",
      currentMode: "acceptEdits",
    });
    expect(list[1]).toEqual(session("b"));
  });

  it("ignores events for sessions that aren't listed", () => {
    const list = [session("a")];
    syncSession(list, { name: "session-status", sessionId: "zzz", status: "ERROR" });
    expect(list[0].status).toBe("IDLE");
  });
});
