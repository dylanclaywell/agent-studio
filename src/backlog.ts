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

export interface EpicGroup {
  /** The epic's id, or null for tasks in no epic. */
  epicId: number | null;
  label: string;
  /** To do first, then Done, then Closed; the file's order within each. */
  tasks: BacklogTask[];
  /** Tasks finished (Done) and counted (all but Closed), for progress. */
  done: number;
  total: number;
}

const STATUS_ORDER: Record<string, number> = { TODO: 0, DONE: 1, CLOSED: 2 };

/** Tasks by epic, in the epics' order, then tasks in no epic. Groups without tasks are
 *  left out. A task whose epic is gone joins the no-epic group. Closed tasks aren't
 *  counted toward progress: they were dropped, not done. */
export function groupByEpic(tasks: BacklogTask[], epics: BacklogEpic[]): EpicGroup[] {
  const known = new Set(epics.map((e) => e.id));
  const slots: { epicId: number | null; label: string }[] = [
    ...epics.map((e) => ({ epicId: e.id, label: e.title })),
    { epicId: null, label: "No epic" },
  ];
  return slots
    .map(({ epicId, label }) => {
      const mine = tasks
        .filter((t) => (t.epicId !== null && known.has(t.epicId) ? t.epicId : null) === epicId)
        .map((t, i) => ({ t, i }))
        .sort((a, b) => (STATUS_ORDER[a.t.status] ?? 3) - (STATUS_ORDER[b.t.status] ?? 3) || a.i - b.i)
        .map(({ t }) => t);
      return {
        epicId,
        label,
        tasks: mine,
        done: mine.filter((t) => t.status === "DONE").length,
        total: mine.filter((t) => t.status !== "CLOSED").length,
      };
    })
    .filter((g) => g.tasks.length > 0);
}

/** The first line of prose in a markdown description, without its markup, for a list
 *  row. Headings, rules and code fences are skipped. */
export function excerpt(markdown: string, max = 140): string {
  let inFence = false;
  for (const raw of markdown.split(/\r?\n/)) {
    const line = raw.trim();
    if (line.startsWith("```")) {
      inFence = !inFence;
      continue;
    }
    if (inFence || !line || /^#{1,6}\s/.test(line) || /^([-*_])\1{2,}$/.test(line)) continue;
    const text = line
      .replace(/^(?:[-*+]|\d+\.)\s+(?:\[[ xX]\]\s+)?/, "")
      .replace(/^>\s?/, "")
      .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(/[*_`~]+/g, "")
      .trim();
    if (!text) continue;
    return text.length > max ? `${text.slice(0, max - 1).trimEnd()}…` : text;
  }
  return "";
}

export type Grouping = "status" | "epic";
const GROUPING_KEY = "agent-studio.backlogGrouping";

/** The backlog's grouping, remembered across restarts. */
export function savedGrouping(
  storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage,
): Grouping {
  try {
    return storage?.getItem(GROUPING_KEY) === "epic" ? "epic" : "status";
  } catch {
    return "status";
  }
}

export function saveGrouping(
  grouping: Grouping,
  storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(GROUPING_KEY, grouping);
  } catch {
    // Not remembered; it starts by status next time.
  }
}
