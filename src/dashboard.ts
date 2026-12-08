// How the dashboard orders sessions: by what needs the user next (design doc §5.1).
// Pure functions, so the ordering is tested without the app.

import type { AttentionItem } from "./events";
import type { Session } from "./types";

export interface NeedsYou {
  session: Session;
  /** Open items, most urgent first. */
  items: AttentionItem[];
}

export interface Dashboard {
  /** Sessions with open items, by their most urgent item, then its age. */
  needsYou: NeedsYou[];
  /** Sessions the agent is working in, most recently updated first. */
  working: Session[];
  /** Everything else, most recently updated first. */
  rest: Session[];
}

const WORKING = new Set(["PROVISIONING", "PLANNING", "RUNNING"]);

const byUpdated = (a: Session, b: Session) => b.updatedAt.localeCompare(a.updatedAt);

/** `items` must be sorted most urgent first (as the attention store keeps them). */
export function groupSessions(sessions: Session[], items: AttentionItem[]): Dashboard {
  const bySession = new Map<string, AttentionItem[]>();
  for (const item of items) {
    const list = bySession.get(item.sessionId);
    if (list) list.push(item);
    else bySession.set(item.sessionId, [item]);
  }

  const needsYou: NeedsYou[] = [];
  const working: Session[] = [];
  const rest: Session[] = [];
  for (const session of sessions) {
    const open = bySession.get(session.id);
    if (open) needsYou.push({ session, items: open });
    else if (WORKING.has(session.status)) working.push(session);
    else rest.push(session);
  }

  // Each list's first item is its most urgent; compare those like the store does.
  needsYou.sort((a, b) => {
    const x = a.items[0];
    const y = b.items[0];
    return x.priority - y.priority || x.createdAt.localeCompare(y.createdAt);
  });
  working.sort(byUpdated);
  rest.sort(byUpdated);
  return { needsYou, working, rest };
}
