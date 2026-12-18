import { describe, expect, it } from "vitest";
import { ThreadScroll, type ScrollBox } from "./threadScroll";

const box = (scrollHeight: number, scrollTop = 0, clientHeight = 360): ScrollBox => ({
  scrollTop,
  scrollHeight,
  clientHeight,
});

describe("ThreadScroll", () => {
  it("puts a thread scrolled partway back at the same offset", () => {
    const t = new ThreadScroll();
    t.record("c1", box(1000, 200));
    const next = box(1200);
    t.restore("c1", next);
    expect(next.scrollTop).toBe(200);
  });

  it("keeps a thread at its end when it grows, so the new reply shows", () => {
    const t = new ThreadScroll();
    t.record("c1", box(1000, 640));
    const next = box(1200);
    t.restore("c1", next);
    expect(next.scrollTop).toBe(1200);
  });

  it("counts a thread a few pixels short of its end as at the end", () => {
    const t = new ThreadScroll();
    t.record("c1", box(1000, 634));
    const next = box(1200);
    t.restore("c1", next);
    expect(next.scrollTop).toBe(1200);

    t.record("c2", box(1000, 600));
    const other = box(1200);
    t.restore("c2", other);
    expect(other.scrollTop).toBe(600);
  });

  it("leaves a thread it knows nothing about at the top", () => {
    const t = new ThreadScroll();
    const next = box(1000);
    t.restore("c1", next);
    expect(next.scrollTop).toBe(0);
  });

  it("forgets threads that are gone", () => {
    const t = new ThreadScroll();
    t.record("c1", box(1000, 200));
    t.record("c2", box(1000, 300));
    t.keep(["c2"]);
    const gone = box(1000);
    const kept = box(1000);
    t.restore("c1", gone);
    t.restore("c2", kept);
    expect(gone.scrollTop).toBe(0);
    expect(kept.scrollTop).toBe(300);
  });
});
