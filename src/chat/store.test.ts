import { describe, expect, it } from "vitest";
import { chatFor, dispatch, onSessionEvent } from "./store";
import type { SessionEvent } from "./events";

describe("session event store", () => {
  it("keeps a separate chat per session and notifies subscribers after updating", () => {
    const seen: string[] = [];
    const stop = onSessionEvent((e) => seen.push(`${e.sessionId}:${chatFor(e.sessionId).items.length}`));

    dispatch({ name: "session-problem", sessionId: "one", message: "boom" } as SessionEvent);
    dispatch({ name: "session-exited", sessionId: "two", error: null } as SessionEvent);
    stop();
    dispatch({ name: "session-problem", sessionId: "one", message: "again" } as SessionEvent);

    expect(chatFor("one").items.map((i) => i.kind === "notice" && i.text)).toEqual(["boom", "again"]);
    expect(chatFor("two").items).toHaveLength(1);
    // Subscribers saw the state already updated, and nothing after unsubscribing.
    expect(seen).toEqual(["one:1", "two:1"]);
  });

  it("returns the same state object for a session every time", () => {
    expect(chatFor("same")).toBe(chatFor("same"));
  });
});
