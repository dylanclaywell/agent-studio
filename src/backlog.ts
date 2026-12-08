// The Backlog view (design doc §5.8). Pure helpers, tested without the app.

import type { BacklogEpic, BacklogTask, TaskStatus } from "./types";

export const STATUS_LABELS: Record<TaskStatus, string> = {
  TODO: "To do",
  DONE: "Done",
  CLOSED: "Closed",
};

export interface StatusGroup {
  status: TaskStatus;
  label: string;
  tasks: BacklogTask[];
}

/** Tasks by status, To do first, each group in the file's order. A status drbacklog
 *  doesn't document is left out rather than guessed at. */
export function groupByStatus(tasks: BacklogTask[]): StatusGroup[] {
  return (Object.keys(STATUS_LABELS) as TaskStatus[]).map((status) => ({
    status,
    label: STATUS_LABELS[status],
    tasks: tasks.filter((t) => t.status === status),
  }));
}

export function epicTitle(epics: BacklogEpic[], id: number | null): string | null {
  if (id === null) return null;
  return epics.find((e) => e.id === id)?.title ?? `Epic #${id}`;
}

/** `file` relative to the repository when it's inside it, else as given. Windows paths
 *  compare without regard to case or slash direction. */
export function relativePath(root: string, file: string): string {
  const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "");
  const r = norm(root);
  const f = norm(file);
  if (f.toLowerCase().startsWith(r.toLowerCase() + "/")) return f.slice(r.length + 1);
  return file;
}

/** Why there's no backlog to show, in the user's terms. drbacklog's own message is
 *  written for an agent ("ask the user…"). */
export function unresolvedReason(root: string, active: string | null): string {
  if (active === null) return "Several backlog files were found and none is chosen for this repository.";
  return `There's no backlog file at ${relativePath(root, active)}.`;
}
