import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ api: { listAttention: vi.fn() } }));

import { api } from "./api";
import { applyAttentionChange, attention, dropSession, itemsFor, startAttention } from "./attention";
import { dispatch } from "./sessionEvents";
import type { AttentionItem, AttentionKind } from "./events";

const PRIORITY: Record<AttentionKind, number> = { PERMISSION: 1, QUESTION: 2, ERROR: 3, FOREIGN_CONVERSATION: 3, REVIEW_READY: 4 };

function item(id: string, kind: AttentionKind, createdAt: string, sessionId = "s1"): AttentionItem {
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
const resolved = (i: AttentionItem) => ({ ...i, resolvedAt: "2026-01-01T00:09:00.000Z" });
const ids = (items: AttentionItem[]) => items.map((i) => i.id);

beforeEach(() => {
  vi.resetAllMocks();
  attention.items = [];
});

describe("attention items", () => {
  it("keeps open items ordered by priority, then age", () => {
    const items: AttentionItem[] = [];
    applyAttentionChange(items, item("review", "REVIEW_READY", "2026-01-01T00:00:00.000Z"));
    applyAttentionChange(items, item("perm-new", "PERMISSION", "2026-01-01T00:02:00.000Z"));
    applyAttentionChange(items, item("error", "ERROR", "2026-01-01T00:01:00.000Z"));
    applyAttentionChange(items, item("perm-old", "PERMISSION", "2026-01-01T00:01:00.000Z"));
    expect(ids(items)).toEqual(["perm-old", "perm-new", "error", "review"]);
  });

  it("removes resolved items and doesn't duplicate repeated ones", () => {
    const items: AttentionItem[] = [];
    const q = item("q", "QUESTION", "2026-01-01T00:00:00.000Z");
    applyAttentionChange(items, q);
    applyAttentionChange(items, q);
    expect(ids(items)).toEqual(["q"]);
    applyAttentionChange(items, resolved(q));
    expect(items).toEqual([]);
    applyAttentionChange(items, resolved(q)); // already gone
    expect(items).toEqual([]);
  });

  it("drops and filters by session", () => {
    const items = [
      item("a", "ERROR", "2026-01-01T00:00:00.000Z", "s1"),
      item("b", "ERROR", "2026-01-01T00:00:00.000Z", "s2"),
      item("c", "PERMISSION", "2026-01-01T00:00:00.000Z", "s1"),
    ];
    expect(ids(itemsFor(items, "s1"))).toEqual(["a", "c"]);
    dropSession(items, "s1");
    expect(ids(items)).toEqual(["b"]);
  });

  it("loads the open items and applies changes that arrive while loading", async () => {
    const loaded = item("loaded", "ERROR", "2026-01-01T00:00:00.000Z");
    const early = item("early", "PERMISSION", "2026-01-01T00:01:00.000Z");
    let finishLoad!: (items: AttentionItem[]) => void;
    vi.mocked(api.listAttention).mockReturnValue(new Promise((r) => (finishLoad = r)));

    const started = startAttention();
    dispatch({ name: "attention-changed", sessionId: "s1", item: early });
    dispatch({ name: "attention-changed", sessionId: "s1", item: resolved(loaded) });
    finishLoad([loaded]);
    const stop = await started;
    // The early resolution wins over the stale loaded copy.
    expect(ids(attention.items)).toEqual(["early"]);

    dispatch({ name: "attention-changed", sessionId: "s1", item: resolved(early) });
    expect(attention.items).toEqual([]);
    stop();
    dispatch({ name: "attention-changed", sessionId: "s1", item: early });
    expect(attention.items).toEqual([]);
  });
});
