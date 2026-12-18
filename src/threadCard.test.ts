// @vitest-environment happy-dom
// What a sent comment's thread says about the agent's reply.
import { describe, expect, it } from "vitest";
import { CommentMenu, commentCard } from "./threadCard";
import type { ReviewComment, ThreadMessage } from "./types";

const noop = () => {};
const message = (author: "user" | "agent", body: string): ThreadMessage =>
  ({ author, body, createdAt: "2026-12-18T10:00:00Z" });
const sent = (thread: ThreadMessage[], missedReply = false) =>
  ({
    id: "c",
    status: "submitted",
    label: "C1",
    filePath: "a.ts",
    side: "modified",
    startLine: 1,
    endLine: 1,
    body: "why?",
    createdAt: "2026-12-18T09:00:00Z",
    thread,
    missedReply,
    textRef: null,
  }) as unknown as ReviewComment;
const card = (c: ReviewComment) =>
  commentCard(c, {
    menu: new CommentMenu(),
    expanded: false,
    replying: false,
    actions: { edit: noop, delete: noop, resolve: noop },
    toggle: noop,
    reply: noop,
    openTerminal: noop,
  });
const waiting = (c: ReviewComment) => card(c).querySelector(".thread-waiting")?.textContent ?? null;

describe("a sent comment's thread", () => {
  it("waits for the agent until it has replied", () => {
    expect(waiting(sent([]))).toBe("Sent as C1. The agent's reply will show here.");
    expect(waiting(sent([message("agent", "Done."), message("user", "Not quite.")]))).toBe(
      "Waiting for the agent's reply.",
    );
  });

  it("stops waiting once a reply arrives, before the turn ends", () => {
    const c = sent([message("agent", "Kept it, because:\n\n```ts\nconst x = 1;\n```")]);
    expect(waiting(c)).toBeNull();
    expect(card(c).textContent).toContain("const x = 1;");
    expect(card(c).querySelector(".thread-pill")?.textContent).toBe("Replied");
    expect(card(sent([])).querySelector(".thread-pill")?.textContent).toBe("Waiting for reply");
  });

  it("says when a turn ended without a reply", () => {
    expect(waiting(sent([], true))).toBe("The agent's turn ended without a reply here. Look in the Agent tab");
  });
});
