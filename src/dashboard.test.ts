import { describe, expect, it } from "vitest";
import { groupSessions, latestActivity } from "./dashboard";
import { addUserMessage, applyEvent, emptyChat } from "./chat/chat";
import type { AttentionItem, AttentionKind, SessionEvent, StreamEvent } from "./chat/events";
import type { Session, SessionStatus } from "./types";

function session(id: string, status: SessionStatus, updatedAt: string): Session {
  return {
    id,
    repoId: "r",
    title: id,
    branchName: id,
    baseBranch: "main",
    worktreePath: `C:\\w\\${id}`,
    claudeSessionId: `c-${id}`,
    status,
    workingMode: "auto",
    currentMode: null,
    copiedFiles: [],
    assignedPort: null,
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt,
    costUsd: 0,
    conversationStarted: true,
  };
}

const PRIORITY: Record<AttentionKind, number> = { PERMISSION: 1, QUESTION: 2, ERROR: 3, REVIEW_READY: 4 };
function item(id: string, sessionId: string, kind: AttentionKind, createdAt: string): AttentionItem {
  return {
    id,
    sessionId,
    kind,
    priority: PRIORITY[kind],
    summary: id,
    payload: null,
    requestId: null,
    createdAt,
    resolvedAt: null,
  };
}

const t = (minute: number) => `2026-01-01T00:${String(minute).padStart(2, "0")}:00.000Z`;

describe("dashboard grouping", () => {
  it("puts sessions that need the user first, by their most urgent item, then its age", () => {
    const sessions = [
      session("review", "NEEDS_REVIEW", t(9)),
      session("old-permission", "AWAITING_USER", t(1)),
      session("crashed", "ERROR", t(8)),
      session("new-permission", "AWAITING_USER", t(7)),
    ];
    // Sorted most urgent first, as the attention store keeps them.
    const items = [
      item("p1", "old-permission", "PERMISSION", t(2)),
      item("p2", "new-permission", "PERMISSION", t(5)),
      item("e", "crashed", "ERROR", t(1)),
      item("e2", "new-permission", "ERROR", t(0)),
      item("r", "review", "REVIEW_READY", t(0)),
    ];
    const g = groupSessions(sessions, items);
    expect(g.needsYou.map((n) => n.session.id)).toEqual([
      "old-permission",
      "new-permission",
      "crashed",
      "review",
    ]);
    expect(g.needsYou[1].items.map((i) => i.id)).toEqual(["p2", "e2"]);
    expect(g.working).toEqual([]);
    expect(g.rest).toEqual([]);
  });

  it("splits the rest into working and idle, most recently updated first", () => {
    const sessions = [
      session("idle-old", "IDLE", t(1)),
      session("running", "RUNNING", t(2)),
      session("merged", "MERGED", t(5)),
      session("planning", "PLANNING", t(4)),
      // Its error was cleared, so it's just idle-looking now.
      session("error-cleared", "ERROR", t(3)),
    ];
    const g = groupSessions(sessions, []);
    expect(g.needsYou).toEqual([]);
    expect(g.working.map((s) => s.id)).toEqual(["planning", "running"]);
    expect(g.rest.map((s) => s.id)).toEqual(["merged", "error-cleared", "idle-old"]);
  });

  it("ignores items for sessions that aren't shown (another repository)", () => {
    const g = groupSessions([session("a", "IDLE", t(1))], [item("x", "elsewhere", "ERROR", t(0))]);
    expect(g.needsYou).toEqual([]);
    expect(g.rest.map((s) => s.id)).toEqual(["a"]);
  });
});

describe("latest activity", () => {
  const stream = (event: StreamEvent): SessionEvent => ({
    name: "session-stream",
    sessionId: "s",
    event: { type: "stream", parentToolUseId: null, event },
  });

  it("describes the newest tool or line of text", () => {
    expect(latestActivity(undefined)).toBeNull();
    const chat = emptyChat();
    expect(latestActivity(chat)).toBeNull();
    addUserMessage(chat, "go");
    expect(latestActivity(chat)).toBe("Starting…");

    applyEvent(chat, stream({ type: "textStart", index: 0 }));
    applyEvent(chat, stream({ type: "textDelta", index: 0, text: "Looking around.\nReading the config  " }));
    expect(latestActivity(chat)).toBe("Reading the config");

    applyEvent(chat, stream({ type: "toolUseStart", index: 1, id: "t1", name: "Bash" }));
    expect(latestActivity(chat)).toBe("Bash");
    applyEvent(chat, stream({ type: "inputJsonDelta", index: 1, partialJson: '{"command":"pnpm test"}' }));
    applyEvent(chat, stream({ type: "blockStop", index: 1 }));
    expect(latestActivity(chat)).toBe("Bash: pnpm test");

    applyEvent(chat, stream({ type: "thinkingStart", index: 2 }));
    expect(latestActivity(chat)).toBe("Thinking…");
  });

  it("shortens a long line", () => {
    const chat = emptyChat();
    applyEvent(chat, stream({ type: "textStart", index: 0 }));
    applyEvent(chat, stream({ type: "textDelta", index: 0, text: "x".repeat(300) }));
    expect(latestActivity(chat)).toHaveLength(120);
  });
});
