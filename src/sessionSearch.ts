// The sidebar's session search: which sessions match what was typed, best first, and the
// shortcut that focuses it. Ctrl+Shift+K, not Ctrl+K: Claude Code's input uses Ctrl+K
// (delete to the end of the line), and the shortcut works over the terminal too.

import { sessionName, type Repository, type Session } from "./types";

export interface SessionMatch {
  session: Session;
  /** What the session is called, as the dashboard shows it. */
  name: string;
  /** Its repository's name, if the repository is known. */
  repo: string | null;
}

/** At most this many matches are offered. */
export const MAX_MATCHES = 8;

/**
 * The sessions matching the query, best first. Every word typed must appear in the session's
 * name, title, branch, repository or task number ("#51" or "51"). A task number typed exactly
 * comes first, then names starting with the query, then the most recently updated.
 */
export function searchSessions(query: string, sessions: Session[], repos: Repository[]): SessionMatch[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const words = q.split(/\s+/);
  const repoNames = new Map(repos.map((r) => [r.id, r.name]));
  const scored = sessions.flatMap((session) => {
    const name = sessionName(session);
    const repo = repoNames.get(session.repoId) ?? null;
    const task = session.taskId === null ? "" : `#${session.taskId}`;
    const haystack = [name, session.title, session.branchName, repo ?? "", task].join("\n").toLowerCase();
    if (!words.every((w) => haystack.includes(w))) return [];
    const exactTask = task !== "" && (q === task || `#${q}` === task);
    const score = exactTask ? 2 : name.toLowerCase().startsWith(q) ? 1 : 0;
    return [{ match: { session, name, repo }, score }];
  });
  scored.sort(
    (a, b) => b.score - a.score || b.match.session.updatedAt.localeCompare(a.match.session.updatedAt),
  );
  return scored.slice(0, MAX_MATCHES).map((s) => s.match);
}

/** Whether a key press is the shortcut that focuses the search: Ctrl+Shift+K (Cmd+Shift+K
 *  on a Mac). */
export function isSearchShortcut(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">): boolean {
  return (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === "k";
}
