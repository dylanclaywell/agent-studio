import { describe, expect, it } from "vitest";
import { dashboardLayout, dashboardRows, repoAttention } from "./dashboard";
import type { AttentionItem, AttentionKind } from "./events";
import type { Session, SessionStatus } from "./types";

function session(
  id: string,
  status: SessionStatus,
  createdAt: string,
  updatedAt = createdAt,
  kind: Session["kind"] = "feature",
): Session {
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
    createdAt,
    updatedAt,
    costUsd: 0,
    conversationStarted: true,
    kind,
    taskId: null,
    firstMessage: null,
  };
}

const PRIORITY: Record<AttentionKind, number> = { PERMISSION: 1, QUESTION: 2, ERROR: 3, FOREIGN_CONVERSATION: 3, REVIEW_READY: 4 };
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

describe("dashboard rows", () => {
  it("lists sessions in creation order, however recently they were updated", () => {
    const sessions = [
      session("third", "RUNNING", t(3), t(9)),
      session("first", "IDLE", t(1), t(2)),
      session("second", "NEEDS_REVIEW", t(2), t(8)),
    ];
    const rows = dashboardRows(sessions, [item("r", "second", "REVIEW_READY", t(8))]);
    expect(rows.map((r) => r.session.id)).toEqual(["first", "second", "third"]);
    // The input isn't reordered in place.
    expect(sessions[0].id).toBe("third");
  });

  it("pins project managers above the sessions, however late they were created", () => {
    const sessions = [session("feature", "IDLE", t(1)), session("pm", "IDLE", t(5), t(5), "pm")];
    expect(dashboardRows(sessions, []).map((r) => r.session.id)).toEqual(["pm", "feature"]);
  });

  it("puts each session's open items on its row, most urgent first", () => {
    const sessions = [session("a", "AWAITING_USER", t(1)), session("b", "IDLE", t(2))];
    // Sorted most urgent first, as the attention store keeps them.
    const items = [item("p", "a", "PERMISSION", t(5)), item("e", "a", "ERROR", t(4))];
    const rows = dashboardRows(sessions, items);
    expect(rows[0].items.map((i) => i.id)).toEqual(["p", "e"]);
    expect(rows[1].items).toEqual([]);
  });

  it("ignores items for sessions that aren't shown (another repository)", () => {
    const rows = dashboardRows([session("a", "IDLE", t(1))], [item("x", "elsewhere", "ERROR", t(0))]);
    expect(rows).toEqual([{ session: expect.objectContaining({ id: "a" }), items: [] }]);
  });
});

describe("dashboard layout", () => {
  const sessions = [
    session("feature", "IDLE", t(1)),
    session("pm", "AWAITING_USER", t(5), t(5), "pm"),
    session("later", "RUNNING", t(6)),
  ];

  it("leads one repository's view with its project manager, out of the session list", () => {
    const layout = dashboardLayout(sessions, [item("q", "pm", "QUESTION", t(7))], false);
    expect(layout.projectManager?.session.id).toBe("pm");
    expect(layout.projectManager?.items.map((i) => i.id)).toEqual(["q"]);
    expect(layout.rows.map((r) => r.session.id)).toEqual(["feature", "later"]);
  });

  it("leaves project managers out of the view of every repository", () => {
    const layout = dashboardLayout(sessions, [], true);
    expect(layout.projectManager).toBeNull();
    expect(layout.rows.map((r) => r.session.id)).toEqual(["feature", "later"]);
  });

  it("has no project manager when the repository has none yet", () => {
    expect(dashboardLayout([session("feature", "IDLE", t(1))], [], false).projectManager).toBeNull();
  });
});

describe("repository attention", () => {
  const sessions = [
    { ...session("a", "NEEDS_REVIEW", t(1)), repoId: "one" },
    { ...session("b", "AWAITING_USER", t(2)), repoId: "two" },
    { ...session("c", "AWAITING_USER", t(3)), repoId: "two" },
    { ...session("d", "IDLE", t(4)), repoId: "three" },
  ];

  it("gives each repository waiting on the user its most urgent kind", () => {
    const items = [
      item("r", "a", "REVIEW_READY", t(5)),
      item("q", "b", "QUESTION", t(6)),
      item("p", "c", "PERMISSION", t(7)),
    ];
    expect(Object.fromEntries(repoAttention(sessions, items, []))).toEqual({
      one: "REVIEW_READY",
      two: "PERMISSION",
    });
  });

  it("marks a staged session only when nothing else is waiting in its repository", () => {
    const staged = ["one", "three", "four"].map((repoId) => ({
      id: repoId, repoId, taskId: null, title: "t", branchName: "b", firstMessage: "m", createdAt: "",
    }));
    const items = [item("r", "a", "REVIEW_READY", t(5)), item("e", "d", "ERROR", t(6))];
    expect(Object.fromEntries(repoAttention(sessions, items, staged))).toEqual({
      one: "REVIEW_READY",
      three: "STAGED",
      four: "STAGED",
    });
  });

  it("leaves out errors and items for sessions it doesn't know", () => {
    const items = [item("e", "d", "ERROR", t(5)), item("r", "gone", "REVIEW_READY", t(6))];
    expect(repoAttention(sessions, items, []).size).toBe(0);
  });
});
