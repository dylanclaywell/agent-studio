// @vitest-environment happy-dom
// Thread cards: what a sent thread says about the agent's reply, and the card's layout.
import { describe, expect, it, vi } from "vitest";
import { CommentMenu, commentCard, type CardOptions } from "./threadCard";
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

const base: ReviewComment = {
  id: "c1",
  sessionId: "s",
  reviewId: "r",
  filePath: "a.ts",
  side: "modified",
  startLine: 1,
  endLine: 1,
  codeSnippet: "x",
  contextBefore: "",
  contextAfter: "",
  anchorRef: "",
  body: "Why?",
  status: "submitted",
  createdAt: new Date().toISOString(),
  label: "C1",
  thread: [],
  missedReply: false,
  outdated: false,
  textRef: null,
  viewLines: [1, 1],
};

function cardFor(c: Partial<ReviewComment>, replying = false) {
  const o = {
    menu: new CommentMenu(),
    expanded: false,
    replying,
    actions: { edit: vi.fn(), delete: vi.fn(), resolve: vi.fn() },
    toggle: vi.fn(),
    reply: vi.fn(),
    openTerminal: vi.fn(),
  } satisfies CardOptions;
  return { node: commentCard({ ...base, ...c }, o), o };
}

describe("a thread card", () => {
  it("heads the thread with its status, lines and length, and names who wrote each message", () => {
    const { node } = cardFor({
      status: "addressed",
      startLine: 3,
      endLine: 5,
      thread: [{ author: "agent", body: "Done.", createdAt: new Date().toISOString() }],
    } as Partial<ReviewComment>);
    const top = node.querySelector(".thread-top")!;
    expect([...top.querySelectorAll(".thread-pill, .thread-where, .thread-count")].map((e) => e.textContent)).toEqual([
      "Replied",
      "Lines 3–5",
      "· 2 comments",
    ]);
    expect(top.querySelector(".thread-tools .thread-resolve")).not.toBeNull();
    const who = [...node.querySelectorAll(".thread-who")].map((e) => e.textContent);
    expect(who[0]).toMatch(/^You · /);
    expect(who[1]).toMatch(/^Agent · .* · replying to C1$/);
  });


  it("resolves a sent or answered thread in one click", () => {
    for (const status of ["submitted", "addressed"] as const) {
      const { node, o } = cardFor({ status });
      const resolve = node.querySelector<HTMLElement>('button[aria-label="Resolve this thread"]')!;
      resolve.click();
      expect(o.actions.resolve).toHaveBeenCalledOnce();
    }
  });

  it("has no resolve button on a draft or a resolved thread", () => {
    expect(cardFor({ status: "draft" }).node.querySelector(".thread-resolve")).toBeNull();
    expect(cardFor({ status: "resolved" }).node.querySelector(".thread-resolve")).toBeNull();
  });

  it("opens a reply from its foot", () => {
    const { node, o } = cardFor({ status: "addressed" });
    node.querySelector<HTMLElement>(".thread-foot .thread-reply")!.click();
    expect(o.reply).toHaveBeenCalledOnce();
  });

  it("gives its foot to the reply box while you reply", () => {
    const { node } = cardFor({ status: "addressed" }, true);
    expect(node.classList.contains("thread-replying")).toBe(true);
    expect(node.querySelector(".thread-foot")).toBeNull();
  });
});
