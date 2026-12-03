import { describe, expect, it } from "vitest";
import { addUserMessage, applyEvent, emptyChat, markAnswered, type ChatItem } from "./chat";
import type { SessionEvent } from "./events";
import { HISTORY_DIVIDER, USER_MESSAGE, replayHistory, type HistoryEvent } from "./history";
import basic from "./fixtures/basic.json";
import permissions from "./fixtures/permissions.json";
import interrupt from "./fixtures/interrupt.json";
import plan from "./fixtures/plan.json";
import question from "./fixtures/question.json";

type Entry = { name: string; [key: string]: unknown };

/** The live chat, as the window showed it while the session ran. */
function live(entries: Entry[]): ChatItem[] {
  const state = emptyChat();
  for (const e of entries) {
    if (e.name === "user-send") addUserMessage(state, e.text as string);
    else if (e.name === "user-answer") markAnswered(state, e.itemId as string, e.answer as string);
    else if (e.name === "user-interrupt") continue;
    else applyEvent(state, e as unknown as SessionEvent);
  }
  return state.items;
}

/** What the backend saves for the same session (mirrors `history::keep`/`compact`). */
function saved(entries: Entry[]): HistoryEvent[] {
  const out: HistoryEvent[] = [];
  for (const e of entries) {
    const { name, sessionId: _, ...payload } = e;
    const event = payload.event as { type?: string; parentToolUseId?: unknown } | undefined;
    const keep =
      name === "user-send" ||
      name === "session-turn" ||
      name === "session-problem" ||
      (name === "session-exited" && payload.error != null) ||
      (name === "session-stream" &&
        (event?.type === "assistant" || event?.type === "user") &&
        event.parentToolUseId == null);
    if (!keep) continue;
    out.push({
      id: out.length + 1,
      name: name === "user-send" ? USER_MESSAGE : name,
      payload: name === "user-send" ? { text: e.text } : payload,
    });
  }
  return out;
}

/** The parts of an item history must reproduce; ids and permission cards aside. */
function comparable(items: ChatItem[]) {
  return items
    .filter((i) => i.kind !== "permission")
    .filter((i) => !(i.kind === "notice" && (i.text === "Agent stopped." || i.text === HISTORY_DIVIDER)))
    .map((i) => {
      if (i.kind === "tool") return { kind: i.kind, id: i.id, name: i.name, input: i.input, result: i.result, state: i.state };
      if (i.kind === "text" || i.kind === "user" || i.kind === "notice") return { kind: i.kind, text: i.text };
      return { kind: "other" };
    });
}

const FIXTURES: [string, Entry[]][] = [
  ["basic", basic as Entry[]],
  ["permissions", permissions as Entry[]],
  ["interrupt", interrupt as Entry[]],
  ["plan", plan as Entry[]],
  ["question", question as Entry[]],
];

describe("chat history", () => {
  it.each(FIXTURES)("replays the %s session like the live chat", (_, entries) => {
    const items = replayHistory("s1", saved(entries));
    expect(comparable(items)).toEqual(comparable(live(entries)));
    expect(items.length).toBeGreaterThan(1);
  });

  it("ends with a divider and leaves nothing in progress", () => {
    const items = replayHistory("s1", saved(interrupt as Entry[]));
    expect(items[items.length - 1]).toMatchObject({ kind: "notice", text: HISTORY_DIVIDER });
    for (const i of items) {
      if (i.kind === "text") expect(i.streaming).toBe(false);
      if (i.kind === "tool") expect(i.state).not.toBe("running");
      if (i.kind !== "tool") expect(i.id.startsWith("history-")).toBe(true);
    }
  });

  it("returns nothing for a session without history", () => {
    expect(replayHistory("s1", [])).toEqual([]);
  });
});
