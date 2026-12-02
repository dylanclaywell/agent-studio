// Keeps the app's session list in step with session events, so the dashboard and the
// chat header show the live status, mode and cost without reloading.

import type { SessionEvent } from "./events";
import type { Session, SessionStatus } from "../types";

/** Applies an event to the matching session in `sessions`, if it's there. */
export function syncSession(sessions: Session[], e: SessionEvent) {
  const s = sessions.find((x) => x.id === e.sessionId);
  if (!s) return;
  switch (e.name) {
    case "session-status":
      s.status = e.status as SessionStatus;
      break;
    case "session-mode":
      s.currentMode = e.mode;
      break;
    case "session-turn":
      s.costUsd += e.costUsd;
      break;
    case "session-stream":
      if (e.event.type === "systemInit") s.conversationStarted = true;
      break;
    default:
      break;
  }
}
