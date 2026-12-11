// Messages waiting to be typed into a session's terminal (reviews, thread replies), and
// why they haven't gone yet. Kept current from the backend's `terminal-outbox` events.

import { reactive } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";

export type Hold = "starting" | "busy" | "typing" | "sending" | "blocked";

export interface Outbox {
  waiting: { id: string; kind: "review" | "approval" | "reply" | "note" }[];
  hold: Hold | null;
}

const outboxes = reactive(new Map<string, Outbox>());

let listening: Promise<unknown> | null = null;

/** Starts following the session's outbox (once per session). */
export function watchOutbox(sessionId: string) {
  listening ??= listen<{ sessionId: string; outbox: Outbox | null }>("terminal-outbox", (e) => {
    if (e.payload.outbox) outboxes.set(e.payload.sessionId, e.payload.outbox);
  });
  if (!outboxes.has(sessionId)) {
    outboxes.set(sessionId, { waiting: [], hold: null });
    api
      .terminalOutbox(sessionId)
      .then((o) => o && outboxes.set(sessionId, o))
      .catch(() => {});
  }
}

/** The session's outbox, once `watchOutbox` has run. Reactive. */
export function outboxFor(sessionId: string): Outbox | undefined {
  return outboxes.get(sessionId);
}

/** The "Send anyway" button, offered while a message waits only because the input box
 * looks unsent. The app can't always tell (after a cursor move, a paste or history
 * recall), so the user, who can see the box, says it's empty. */
export const sendAnyway = {
  label: "Send anyway",
  title:
    "The input box is empty, send it now. If there's text in the box, it's sent along with the message.",
};

/** Whether to offer "Send anyway". */
export function canSendAnyway(o: Outbox | undefined): boolean {
  return !!o && o.waiting.length > 0 && o.hold === "typing";
}

/** One line on what's waiting and when it'll go, or null if nothing waits. */
export function describeOutbox(o: Outbox | undefined): string | null {
  if (!o || o.waiting.length === 0) return null;
  const first = { review: "Your review", approval: "Your approval", reply: "Your reply", note: "A note from the app" }[o.waiting[0].kind];
  const more = o.waiting.length > 1 ? ` (and ${o.waiting.length - 1} more)` : "";
  const when: Record<Hold, string> = {
    starting: "is waiting for the agent to start in the terminal",
    busy: "will go into the terminal when the agent finishes its turn",
    typing: "is waiting because you have unsent text in the terminal; send or clear it",
    sending: "is being sent into the terminal",
    blocked: "is held while the terminal is in another session's conversation",
  };
  return `${first}${more} ${o.hold ? when[o.hold] : "is about to go into the terminal"}.`;
}
