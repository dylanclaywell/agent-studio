// How the dashboard lists sessions (design doc §5.1): one list in a fixed order, so a
// row never moves and the user's eye can learn where each session is. What needs the
// user shows on the session's own row. Pure functions, so it's tested without the app.

import type { AttentionItem } from "./events";
import type { Session } from "./types";

export interface DashboardRow {
  session: Session;
  /** Open items, most urgent first. */
  items: AttentionItem[];
}

/** Project managers first, then sessions in the order they were created, each with its
 * open items. `items` must be
 * sorted most urgent first (as the attention store keeps them). */
export function dashboardRows(sessions: Session[], items: AttentionItem[]): DashboardRow[] {
  const bySession = new Map<string, AttentionItem[]>();
  for (const item of items) {
    const list = bySession.get(item.sessionId);
    if (list) list.push(item);
    else bySession.set(item.sessionId, [item]);
  }
  return sessions
    .slice()
    .sort(
      (a, b) =>
        Number(b.kind === "pm") - Number(a.kind === "pm") ||
        a.createdAt.localeCompare(b.createdAt) ||
        a.id.localeCompare(b.id),
    )
    .map((session) => ({ session, items: bySession.get(session.id) ?? [] }));
}

export interface DashboardLayout {
  /** The repository's project manager, shown above its sessions; null when showing
   * every repository, where project managers aren't shown at all. */
  projectManager: DashboardRow | null;
  /** The feature sessions, in the fixed order of `dashboardRows`. */
  rows: DashboardRow[];
}

/** Splits the dashboard into the project manager and the sessions under it. One
 * repository's view leads with its project manager; the view of every repository
 * leaves project managers out, since each belongs to its own repository. */
export function dashboardLayout(
  sessions: Session[],
  items: AttentionItem[],
  allRepositories: boolean,
): DashboardLayout {
  const rows = dashboardRows(sessions, items);
  const pm = allRepositories ? undefined : rows.find((r) => r.session.kind === "pm");
  return { projectManager: pm ?? null, rows: rows.filter((r) => r.session.kind !== "pm") };
}
