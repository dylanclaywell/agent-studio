import { describe, expect, it } from "vitest";
import { conversation, missedReplies, shownThreads } from "./conversation";
import type { Review, ReviewComment } from "./types";

const comment = (id: string, over: Partial<ReviewComment> = {}): ReviewComment => ({
  id,
  sessionId: "s",
  reviewId: null,
  filePath: "a.ts",
  side: "modified",
  startLine: 1,
  endLine: 1,
  codeSnippet: "",
  contextBefore: "",
  contextAfter: "",
  anchorRef: "",
  body: id,
  status: "draft",
  createdAt: "2026-12-10T10:00:00.000Z",
  label: null,
  thread: [],
  missedReply: false,
  outdated: false,
  textRef: null,
  viewLines: null,
  ...over,
});

const review = (id: string, submittedAt: string, commentIds: string[], approval = false): Review => ({
  id,
  sessionId: "s",
  summary: null,
  approval,
  commentIds,
  submittedAt,
});

describe("the conversation view's grouping", () => {
  it("puts reviews oldest first, each followed by its comments in label order", () => {
    const comments = [
      comment("c2", { status: "addressed", label: "C2", reviewId: "r1" }),
      comment("c1", { status: "resolved", label: "C1", reviewId: "r1" }),
      comment("c3", { status: "submitted", label: "C3", reviewId: "r2" }),
    ];
    const reviews = [
      review("r2", "2026-12-10T12:00:00.000Z", ["c3"]),
      review("r1", "2026-12-10T11:00:00.000Z", ["c1", "c2"]),
      review("a1", "2026-12-10T13:00:00.000Z", [], true),
    ];
    const { entries, drafts } = conversation(reviews, comments);
    expect(entries.map((e) => [e.review.id, e.threads.map((t) => t.id)])).toEqual([
      ["r1", ["c1", "c2"]],
      ["r2", ["c3"]],
      ["a1", []],
    ]);
    expect(drafts).toEqual([]);
  });

  it("lists drafts last by file and line, outdated ones included", () => {
    const comments = [
      comment("late", { filePath: "b.ts", startLine: 1 }),
      comment("gone", { filePath: "a.ts", startLine: 9, outdated: true }),
      comment("first", { filePath: "a.ts", startLine: 2 }),
      comment("sent", { status: "submitted", label: "C1", reviewId: "r1" }),
    ];
    const { entries, drafts } = conversation([review("r1", "2026-12-10T11:00:00.000Z", ["sent"])], comments);
    expect(drafts.map((d) => d.id)).toEqual(["first", "gone", "late"]);
    expect(entries[0].threads.map((t) => t.id)).toEqual(["sent"]);
  });
});

describe("the conversation view's filter", () => {
  const threads = [
    comment("open", { status: "addressed", label: "C1" }),
    comment("done", { status: "resolved", label: "C2" }),
    comment("draft"),
  ];

  it("hides resolved threads under Open, and shows all under All", () => {
    expect(shownThreads(threads, "open").map((c) => c.id)).toEqual(["open", "draft"]);
    expect(shownThreads(threads, "all").map((c) => c.id)).toEqual(["open", "done", "draft"]);
  });

  it("counts the threads whose turn ended without answering them", () => {
    const missed = [
      comment("a", { status: "submitted", missedReply: true }),
      comment("b", { status: "submitted" }),
      // Answered since, or resolved: nothing left to look at.
      comment("c", { status: "addressed", missedReply: true }),
      comment("d", { status: "resolved", missedReply: true }),
    ];
    expect(missedReplies(missed).map((c) => c.id)).toEqual(["a"]);
  });
});
