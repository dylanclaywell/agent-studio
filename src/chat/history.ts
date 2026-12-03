// Earlier conversation: the chat events the backend saved (history.rs), rebuilt into chat
// items with the same reducer as live events. Saved events are complete messages, not
// streaming deltas; the reducer builds text from complete messages when nothing streamed.

import { addUserMessage, applyEvent, emptyChat, type ChatItem } from "./chat";
import type { SessionEvent } from "./events";

/** One saved event, as `chat_history` returns it. */
export interface HistoryEvent {
  id: number;
  name: string;
  payload: Record<string, unknown>;
}

/** Saved by the backend for what the user sent (the live chat shows its own copy). */
export const USER_MESSAGE = "user-message";

export const HISTORY_DIVIDER = "Earlier conversation above";

/**
 * The chat items for saved events, settled (nothing streaming or running), followed by
 * a divider notice. Item ids are prefixed so they can't clash with live items. Empty
 * if there is no history.
 */
export function replayHistory(sessionId: string, events: HistoryEvent[]): ChatItem[] {
  const state = emptyChat();
  for (const e of events) {
    if (e.name === USER_MESSAGE) {
      addUserMessage(state, String(e.payload.text ?? ""));
    } else {
      applyEvent(state, { ...e.payload, name: e.name, sessionId } as SessionEvent);
    }
  }
  if (state.items.length === 0) return [];
  const items = state.items.map((item): ChatItem => {
    // Tool ids come from the CLI and stay unique; the others are counters.
    const id = item.kind === "tool" ? item.id : `history-${item.id}`;
    if (item.kind === "text") return { ...item, id, streaming: false };
    if (item.kind === "tool" && item.state === "running") return { ...item, id, state: "done" };
    return { ...item, id };
  });
  items.push({ kind: "notice", id: "history-divider", level: "info", text: HISTORY_DIVIDER });
  return items;
}
