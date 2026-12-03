import { describe, expect, it } from "vitest";
import {
  addUserMessage,
  applyEvent,
  emptyChat,
  markAnswered,
  toolSummary,
  type ChatItem,
  type ChatState,
} from "./chat";
import type { SessionEvent } from "./events";
import basic from "./fixtures/basic.json";
import permissions from "./fixtures/permissions.json";
import interrupt from "./fixtures/interrupt.json";
import plan from "./fixtures/plan.json";
import question from "./fixtures/question.json";
import { isQuestion, questionsOf } from "./question";

// The fixtures are what the backend emitted for recorded CLI sessions, interleaved with
// the user's actions (see `sessions::tests::frontend_fixtures_are_current` in Rust).
type Entry = { name: string; [key: string]: unknown };

function replay(entries: Entry[]): ChatState {
  const state = emptyChat();
  for (const e of entries) {
    if (e.name === "user-send") addUserMessage(state, e.text as string);
    else if (e.name === "user-answer") markAnswered(state, e.itemId as string, e.answer as string);
    else if (e.name === "user-interrupt") continue;
    else applyEvent(state, e as unknown as SessionEvent);
  }
  return state;
}

function ofKind<K extends ChatItem["kind"]>(state: ChatState, kind: K) {
  return state.items.filter((i): i is Extract<ChatItem, { kind: K }> => i.kind === kind);
}

function expectSettled(state: ChatState) {
  expect(state.thinking).toBe(false);
  expect(ofKind(state, "text").every((t) => !t.streaming)).toBe(true);
  expect(ofKind(state, "tool").every((t) => t.state !== "running")).toBe(true);
  expect(ofKind(state, "permission").every((p) => p.state === "answered")).toBe(true);
}

describe("replaying recorded sessions", () => {
  it("shows a simple turn once, without duplicating the final message", () => {
    const s = replay(basic as Entry[]);
    expect(s.items.map((i) => i.kind)).toEqual(["user", "text", "notice"]);
    expect(ofKind(s, "text")[0].text).toBe("pineapple");
    expect(ofKind(s, "notice")[0].text).toBe("Agent stopped.");
    expect(s.costUsd).toBeGreaterThan(0);
    expect(s.model).toBe("claude-haiku-5-5");
    expect(s.cliVersion).toMatch(/^\d+\.\d+\.\d+/);
    expectSettled(s);
  });

  it("shows tool calls, their results, and answered permission requests", () => {
    const s = replay(permissions as Entry[]);
    expect(ofKind(s, "user")).toHaveLength(3);

    const tools = ofKind(s, "tool");
    expect(tools.map((t) => t.name)).toEqual(["Write", "Write", "Bash"]);
    expect(tools.map((t) => t.state)).toEqual(["done", "done", "error"]);
    expect((tools[0].input as { content: string }).content).toBe("a");
    expect(String(tools[2].result)).toContain("Not now");

    const cards = ofKind(s, "permission");
    expect(cards.map((c) => [c.request.toolName, c.answer])).toEqual([
      ["Write", "allowForSession"],
      ["Bash", "deny"],
    ]);
    expect(s.mode).toBe("acceptEdits");
    // The CLI's final running total equals the sum of the per-turn costs.
    const turns = (permissions as Entry[]).filter((e) => e.name === "session-turn");
    const last = turns[turns.length - 1].result as { totalCostUsd: number };
    expect(s.costUsd).toBeCloseTo(last.totalCostUsd, 9);
    expectSettled(s);
  });

  it("notes an interrupt once and carries on with the next turn", () => {
    const s = replay(interrupt as Entry[]);
    const notices = ofKind(s, "notice").map((n) => n.text);
    expect(notices).toEqual(["Interrupted.", "Agent stopped."]);
    const texts = ofKind(s, "text").map((t) => t.text);
    expect(texts[0].length).toBeGreaterThan(0); // the part streamed before the interrupt
    expect(texts[texts.length - 1]).toBe("still-here");
    expectSettled(s);
  });

  it("shows the plan approval card and leaves plan mode after approval", () => {
    const s = replay(plan as Entry[]);
    const card = ofKind(s, "permission")[0];
    expect(card.request.toolName).toBe("ExitPlanMode");
    expect(card.answer).toBe("allowOnce");
    expect(String((card.request.input as { plan: string }).plan)).toContain("notes.txt");
    expect(s.mode).not.toBe("plan");
    const writes = ofKind(s, "tool").filter((t) => t.name === "Write");
    expect(writes.some((w) => toolSummary(w.name, w.input).endsWith("notes.txt"))).toBe(true);
    expectSettled(s);
  });

  it("shows an agent question as a card with its options, answered once", () => {
    const s = replay(question as Entry[]);
    const cards = ofKind(s, "permission");
    expect(cards).toHaveLength(1);
    expect(isQuestion(cards[0].request)).toBe(true);
    expect(questionsOf(cards[0].request)[0].options.map((o) => o.label)).toEqual(["Red", "Green", "Blue"]);
    expect(cards[0].answer).toBe("Blue");
    const texts = ofKind(s, "text");
    expect(texts[texts.length - 1].text).toBe("You chose Blue.");
    expectSettled(s);
  });
});

describe("individual events", () => {
  const ev = (e: SessionEvent) => e;

  it("adds a permission card once, and marks it answered when resolved elsewhere", () => {
    const s = emptyChat();
    const request = {
      requestId: "r1",
      toolName: "Bash",
      displayName: null,
      input: { command: "ls" },
      description: null,
      permissionSuggestions: [],
      toolUseId: "t1",
    };
    const item = {
      id: "item-1",
      sessionId: "s",
      kind: "PERMISSION" as const,
      priority: 1,
      summary: "Run: ls",
      payload: request,
      requestId: "r1",
      createdAt: "2026-01-01T00:00:00.000Z",
      resolvedAt: null,
    };
    applyEvent(s, ev({ name: "attention-changed", sessionId: "s", item }));
    applyEvent(s, ev({ name: "attention-changed", sessionId: "s", item }));
    expect(ofKind(s, "permission").map((c) => c.id)).toEqual(["item-1"]);
    const resolved = { ...item, resolvedAt: "2026-01-01T00:00:01.000Z" };
    applyEvent(s, ev({ name: "attention-changed", sessionId: "s", item: resolved }));
    expect(ofKind(s, "permission")[0].state).toBe("answered");
    expect(ofKind(s, "permission")[0].answer).toBeNull();
  });

  it("leaves errors and review-ready items out of the chat", () => {
    const s = emptyChat();
    for (const kind of ["ERROR", "REVIEW_READY"] as const) {
      applyEvent(s, ev({
        name: "attention-changed",
        sessionId: "s",
        item: {
          id: kind, sessionId: "s", kind, priority: 3, summary: "x", payload: null,
          requestId: null, createdAt: "2026-01-01T00:00:00.000Z", resolvedAt: null,
        },
      }));
    }
    expect(s.items).toEqual([]);
  });

  it("reports problems, crashes and failed turns as error notices", () => {
    const s = emptyChat();
    applyEvent(s, ev({ name: "session-problem", sessionId: "s", message: "refused" }));
    applyEvent(s, ev({ name: "session-exited", sessionId: "s", error: "the CLI exited unexpectedly" }));
    applyEvent(
      s,
      ev({
        name: "session-turn",
        sessionId: "s",
        costUsd: 0,
        result: {
          subtype: "error_max_turns",
          isError: true,
          result: null,
          errors: ["too many turns"],
          totalCostUsd: 0,
          permissionDenials: [],
          sessionId: null,
        },
      }),
    );
    const notices = ofKind(s, "notice");
    expect(notices.every((n) => n.level === "error")).toBe(true);
    expect(notices.map((n) => n.text)).toEqual([
      "refused",
      "the CLI exited unexpectedly",
      "The turn ended with an error (error_max_turns): too many turns",
    ]);
  });

  it("ignores subagent stream events and unknown events", () => {
    const s = emptyChat();
    applyEvent(
      s,
      ev({
        name: "session-stream",
        sessionId: "s",
        event: { type: "stream", parentToolUseId: "task-1", event: { type: "textStart", index: 0 } },
      }),
    );
    applyEvent(s, ev({ name: "session-stream", sessionId: "s", event: { type: "unknown", kind: "x" } }));
    expect(s.items).toEqual([]);
  });
});

describe("toolSummary", () => {
  it("uses the most telling input field, on one line", () => {
    expect(toolSummary("Bash", { command: "git status\ngit log" })).toBe("git status");
    expect(toolSummary("Write", { file_path: "C:\\x\\a.txt", content: "a" })).toBe("C:\\x\\a.txt");
    expect(toolSummary("Grep", { pattern: "TODO" })).toBe("TODO");
    expect(toolSummary("Mystery", {})).toBe("Mystery");
    expect(toolSummary("Mystery", null)).toBe("Mystery");
    expect(toolSummary("Bash", { command: "x".repeat(200) })).toHaveLength(120);
  });
});
