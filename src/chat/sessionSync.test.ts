import { describe, expect, it } from "vitest";
import { syncSession } from "./sessionSync";
import type { Session } from "../types";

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
  };
}

describe("syncSession", () => {
  it("updates status, mode, cost and conversation state of the matching session", () => {
    const list = [session("a"), session("b")];
    syncSession(list, { name: "session-status", sessionId: "a", status: "RUNNING" });
    syncSession(list, { name: "session-mode", sessionId: "a", mode: "acceptEdits" });
    syncSession(list, {
      name: "session-turn",
      sessionId: "a",
      costUsd: 0.25,
      result: {
        subtype: "success",
        isError: false,
        result: "ok",
        errors: [],
        totalCostUsd: 0.25,
        permissionDenials: [],
        sessionId: null,
      },
    });
    syncSession(list, {
      name: "session-stream",
      sessionId: "a",
      event: {
        type: "systemInit",
        sessionId: "c",
        cwd: null,
        model: null,
        permissionMode: "auto",
        claudeCodeVersion: null,
        tools: [],
        mcpServers: [],
        skills: [],
        agents: [],
        slashCommands: [],
        plugins: [],
      },
    });

    expect(list[0]).toMatchObject({
      status: "RUNNING",
      currentMode: "acceptEdits",
      costUsd: 0.75,
      conversationStarted: true,
    });
    expect(list[1]).toEqual(session("b"));
  });

  it("ignores events for sessions that aren't listed", () => {
    const list = [session("a")];
    syncSession(list, { name: "session-status", sessionId: "zzz", status: "ERROR" });
    expect(list[0].status).toBe("IDLE");
  });
});
