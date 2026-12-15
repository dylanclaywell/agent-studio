// How the dashboard lists sessions (design doc §5.1): one list in a fixed order, so a
// row never moves and the user's eye can learn where each session is. What needs the
// user shows on the session's own row. Pure functions, so it's tested without the app.

import type { AttentionItem, AttentionKind } from "./events";
import type { Session, StagedSession } from "./types";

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

/** The kinds of item that put a dot by a repository in the sidebar. */
const SIDEBAR_KINDS: AttentionKind[] = ["PERMISSION", "QUESTION", "REVIEW_READY"];

/** What a repository's dot stands for: the kind of item waiting, or a staged session. */
export type WaitingKind = AttentionKind | "STAGED";

/** For each repository with a session waiting on the user (a permission, a question or
 * changes ready to review), the most urgent kind waiting, for the dot by it in the
 * sidebar. A staged session counts when nothing else is waiting: no agent is held up by
 * it. `sessions` must cover every repository. */
export function repoAttention(
  sessions: Session[],
  items: AttentionItem[],
  staged: StagedSession[],
): Map<string, WaitingKind> {
  const repoOf = new Map(sessions.map((s) => [s.id, s.repoId]));
  const best = new Map<string, AttentionItem>();
  for (const item of items) {
    const repoId = repoOf.get(item.sessionId);
    if (!repoId || !SIDEBAR_KINDS.includes(item.kind)) continue;
    const current = best.get(repoId);
    if (!current || item.priority < current.priority) best.set(repoId, item);
  }
  return new Map<string, WaitingKind>([
    ...staged.map((s) => [s.repoId, "STAGED"] as const),
    ...[...best].map(([repoId, item]) => [repoId, item.kind] as const),
  ]);
}
