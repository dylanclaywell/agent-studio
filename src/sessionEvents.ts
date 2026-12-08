// One listener for the session events the app follows, set up once for the whole app.

import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { SESSION_EVENT_NAMES, type SessionEvent } from "./events";

const subscribers = new Set<(e: SessionEvent) => void>();

/** Calls `fn` for every session event. Returns a function that stops it. */
export function onSessionEvent(fn: (e: SessionEvent) => void): () => void {
  subscribers.add(fn);
  return () => subscribers.delete(fn);
}

/** Passes an event on as if it came from the backend. Exported for tests. */
export function dispatch(e: SessionEvent) {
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
