import type { Session } from "./types";

/**
 * The repository's feature sessions, which have to be removed (worktree and all) before
 * the repository can be. Its project manager doesn't block: it goes with the repository.
 */
export function sessionsBlockingRemoval(sessions: Session[], repoId: string): Session[] {
  return sessions
    .filter((s) => s.repoId === repoId && s.kind === "feature")
    .sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: "base" }));
}
