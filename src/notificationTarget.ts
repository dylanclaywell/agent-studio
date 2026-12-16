// What a click on a desktop notification opens. The backend picks the target when it
// shows the notification (src-tauri/src/notify.rs); by the time it's clicked, the
// session or repository may be gone.

import type { Repository, Session } from "./types";

/** Mirrors `Target` in src-tauri/src/notify.rs. */
export type NotificationTarget =
  | { view: "terminal" | "review"; sessionId: string }
  | { view: "repository"; repoId: string };

/** What to show, with the repository to select (null for all of them). */
export type NotificationView =
  | { show: "terminal" | "review"; session: Session; repoId: string | null }
  | { show: "dashboard"; repoId: string | null };

/** `sessions` and `repos` must be all of them, not just the selected repository's. */
export function viewFor(
  target: NotificationTarget,
  sessions: Session[],
  repos: Repository[],
  selectedRepoId: string | null,
): NotificationView {
  if (target.view === "repository") {
    const known = repos.some((r) => r.id === target.repoId);
    return { show: "dashboard", repoId: known ? target.repoId : selectedRepoId };
  }
  const session = sessions.find((s) => s.id === target.sessionId);
  if (!session) return { show: "dashboard", repoId: selectedRepoId };
  return {
    // A project manager has no review.
    show: session.kind === "pm" ? "terminal" : target.view,
    session,
    // With every repository showing, the session is already among them.
    repoId: selectedRepoId === null ? null : session.repoId,
  };
}
