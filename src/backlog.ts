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

/** How a task matches a search, higher is better, or null when it doesn't. Each word of
 *  the query must match somewhere: the number (`12` or `#12`), the title (whole, at a
 *  word's start, or fuzzily as letters in order), or the description or epic as typed.
 *  Fuzzy title matches score lower the more spread out they are. */
export function matchScore(task: BacklogTask, epic: string | null, query: string): number | null {
  const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return 0;
  const title = task.title.toLowerCase();
  const rest = `${task.description}\n${epic ?? ""}`.toLowerCase();
  let total = 0;
  for (const term of terms) {
    const score = termScore(term, task.id, title, rest);
    if (score === null) return null;
    total += score;
  }
  return total;
}

function termScore(term: string, id: number, title: string, rest: string): number | null {
  const num = term.replace(/^#/, "");
  if (/^\d+$/.test(num) && String(id) === num) return 10;
  const at = title.indexOf(term);
  if (at >= 0) return at === 0 || !/[a-z0-9]/.test(title[at - 1]) ? 8 : 6;
  const span = fuzzySpan(term, title);
  // Letters scattered across a long title are noise rather than a match.
  if (span !== null && span <= term.length * 3) return 4 * (term.length / span);
  if (term.length > 1 && rest.includes(term)) return 1;
  return null;
}

/** The length of the shortest stretch of `text` holding `term`'s letters in order, or
 *  null when they aren't all there. */
function fuzzySpan(term: string, text: string): number | null {
  let best: number | null = null;
  for (let start = text.indexOf(term[0]); start >= 0; start = text.indexOf(term[0], start + 1)) {
    let i = start;
    let ok = true;
    for (let k = 1; k < term.length; k++) {
      i = text.indexOf(term[k], i + 1);
      if (i < 0) {
        ok = false;
        break;
      }
    }
    if (!ok) break;
    if (best === null || i - start + 1 < best) best = i - start + 1;
  }
  return best;
}

export const SORT_KEYS = ["file", "priority", "title", "number", "created"] as const;
export type SortKey = (typeof SORT_KEYS)[number];
export const SORT_LABELS: Record<SortKey, string> = {
  file: "File order",
  priority: "Priority",
  title: "Title",
  number: "Number",
  created: "Created",
};

const PRIORITY_RANK: Record<string, number> = { HIGH: 0, MEDIUM: 1, LOW: 2 };

/** Tasks in `key`'s order: highest priority, A to Z, lowest number, newest first; or
 *  the other way round when `reversed`. Tasks without a priority or date stay last
 *  either way, and ties keep the file's order. */
export function sortTasks(tasks: BacklogTask[], key: SortKey, reversed = false): BacklogTask[] {
  const dir = reversed ? -1 : 1;
  const compare = (a: BacklogTask, b: BacklogTask): number => {
    switch (key) {
      case "priority": {
        if (!a.priority || !b.priority) return Number(!a.priority) - Number(!b.priority);
        return dir * ((PRIORITY_RANK[a.priority] ?? 3) - (PRIORITY_RANK[b.priority] ?? 3));
      }
      case "title":
        return dir * a.title.localeCompare(b.title, undefined, { sensitivity: "base", numeric: true });
      case "number":
        return dir * (a.id - b.id);
      case "created": {
        if (!a.created || !b.created) return Number(!a.created) - Number(!b.created);
        return dir * b.created.localeCompare(a.created);
      }
      default:
        return 0;
    }
  };
  const indexed = tasks.map((t, i) => ({ t, i }));
  if (key === "file") return reversed ? indexed.reverse().map(({ t }) => t) : tasks.slice();
  return indexed.sort((a, b) => compare(a.t, b.t) || a.i - b.i).map(({ t }) => t);
}

export interface SortChoice {
  key: SortKey;
  reversed: boolean;
}
const SORT_KEY = "agent-studio.backlogSort";

/** The backlog's sort, remembered across restarts. */
export function savedSort(
  storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage,
): SortChoice {
  try {
    const raw = JSON.parse(storage?.getItem(SORT_KEY) ?? "null");
    if (raw && raw.key in SORT_LABELS) return { key: raw.key, reversed: raw.reversed === true };
  } catch {
    // Unreadable: the default.
  }
  return { key: "file", reversed: false };
}

export function saveSort(
  sort: SortChoice,
  storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(SORT_KEY, JSON.stringify(sort));
  } catch {
    // Not remembered; file order next time.
  }
}
