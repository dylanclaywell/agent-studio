// One listener for all session events, set up once for the whole app. Each session's
// chat state is kept here, so a session's chat keeps updating while it isn't open.

import { reactive } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { applyEvent, emptyChat, type ChatState } from "./chat";
import { SESSION_EVENT_NAMES, type SessionEvent } from "./events";

const chats = reactive(new Map<string, ChatState>());
const subscribers = new Set<(e: SessionEvent) => void>();

/** The chat state for a session, created empty on first use. Reactive. */
export function chatFor(sessionId: string): ChatState {
  let chat = chats.get(sessionId);
  if (!chat) {
    chats.set(sessionId, emptyChat());
    chat = chats.get(sessionId)!;
  }
  return chat;
}

/** The chat state for a session if it has one, without creating it (safe in render). */
export function peekChat(sessionId: string): ChatState | undefined {
  return chats.get(sessionId);
}

/** Calls `fn` for every session event, after the chat state is updated. */
export function onSessionEvent(fn: (e: SessionEvent) => void): () => void {
  subscribers.add(fn);
  return () => subscribers.delete(fn);
}

/** Applies an event as if it came from the backend. Exported for tests. */
export function dispatch(e: SessionEvent) {
  applyEvent(chatFor(e.sessionId), e);
  subscribers.forEach((fn) => fn(e));
}

/** Starts listening. Returns a function that stops all the listeners. */
export async function startSessionEvents(): Promise<UnlistenFn> {
  const unlisteners = await Promise.all(
    SESSION_EVENT_NAMES.map((name) =>
      listen<Record<string, unknown>>(name, (e) => {
        dispatch({ name, ...e.payload } as SessionEvent);
      }),
    ),
  );
  return () => unlisteners.forEach((u) => u());
}
