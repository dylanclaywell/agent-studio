// The Review view (design doc §5.5): pure helpers, tested without the app.

import type { BranchCommit, ChangedFile, ReviewComment, ReviewRange } from "./types";

export interface FolderGroup {
  /** Repo-relative folder, "" for the top level. */
  folder: string;
  files: ChangedFile[];
}

export function folderOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

export function fileName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** Files grouped by folder, folders in path order (top level first), files by name. */
export function groupByFolder(files: ChangedFile[]): FolderGroup[] {
  const groups = new Map<string, ChangedFile[]>();
  for (const f of files) {
    const folder = folderOf(f.path);
    if (!groups.has(folder)) groups.set(folder, []);
    groups.get(folder)!.push(f);
  }
  return [...groups.entries()]
    .sort(([a], [b]) => (a === "" ? -1 : b === "" ? 1 : a.localeCompare(b)))
    .map(([folder, list]) => ({
      folder,
      files: list.sort((a, b) => fileName(a.path).localeCompare(fileName(b.path))),
    }));
}

/** Total added and removed lines; binary files don't count. */
export function totals(files: ChangedFile[]): { additions: number; deletions: number } {
  return files.reduce(
    (t, f) => ({ additions: t.additions + (f.additions ?? 0), deletions: t.deletions + (f.deletions ?? 0) }),
    { additions: 0, deletions: 0 },
  );
}

/** A one-letter badge for a file's status, as git shows it. */
export function statusLetter(f: ChangedFile): string {
  if (f.untracked) return "U";
  return { added: "A", modified: "M", deleted: "D", renamed: "R", conflicted: "!" }[f.status];
}

/** The file to show after the list reloads: the same one if it's still there, else the first. */
export function keepSelection(files: ChangedFile[], selected: string | null): string | null {
  if (selected && files.some((f) => f.path === selected)) return selected;
  return groupByFolder(files)[0]?.files[0]?.path ?? null;
}

const LANGUAGE_BY_EXTENSION: Record<string, string> = {
  ts: "typescript", tsx: "typescript", mts: "typescript", cts: "typescript",
  js: "javascript", jsx: "javascript", mjs: "javascript", cjs: "javascript",
  vue: "html", html: "html", htm: "html",
  css: "css", scss: "scss", less: "less",
  json: "json", jsonc: "json",
  md: "markdown", markdown: "markdown",
  rs: "rust", toml: "ini", ini: "ini", yaml: "yaml", yml: "yaml",
  cs: "csharp", csproj: "xml", props: "xml", targets: "xml", xml: "xml", sln: "plaintext",
  cshtml: "razor", razor: "razor",
  sql: "sql", py: "python", go: "go", java: "java", kt: "kotlin",
  sh: "shell", bash: "shell", ps1: "powershell", psm1: "powershell", bat: "bat", cmd: "bat",
  dockerfile: "dockerfile",
};

/** The Monaco language for a file, from its name; plain text when unknown. */
export function languageFor(path: string): string {
  const name = fileName(path).toLowerCase();
  if (name === "dockerfile" || name.startsWith("dockerfile.")) return "dockerfile";
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return "plaintext";
  return LANGUAGE_BY_EXTENSION[name.slice(dot + 1)] ?? "plaintext";
}

export type DiffLayout = "split" | "inline";

const LAYOUT_KEY = "agent-studio.diffLayout";

/** The diff layout the user last picked; split by default. */
export function savedLayout(storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage): DiffLayout {
  try {
    return storage?.getItem(LAYOUT_KEY) === "inline" ? "inline" : "split";
  } catch {
    return "split";
  }
}

export function saveLayout(
  layout: DiffLayout,
  storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(LAYOUT_KEY, layout);
  } catch {
    // Not remembered; the default is fine.
  }
}

/** A line range to comment on, 1-based and inclusive. */
export interface LineRange {
  startLine: number;
  endLine: number;
}

/**
 * The lines a gutter click comments on: the selection if it covers the clicked line,
 * otherwise just that line. A selection ending at column 1 doesn't include that line.
 */
export function commentRange(
  clickedLine: number,
  selection: { startLineNumber: number; endLineNumber: number; endColumn: number } | null,
): LineRange {
  if (selection) {
    let end = selection.endLineNumber;
    if (selection.endColumn === 1 && end > selection.startLineNumber) end -= 1;
    if (clickedLine >= selection.startLineNumber && clickedLine <= end) {
      return { startLine: selection.startLineNumber, endLine: end };
    }
  }
  return { startLine: clickedLine, endLine: clickedLine };
}

/** "line 4" or "lines 4–7". */
export function linesLabel(r: LineRange): string {
  return r.startLine === r.endLine ? `line ${r.startLine}` : `lines ${r.startLine}–${r.endLine}`;
}

/** How many draft comments each file has. */
export function draftCounts(comments: { filePath: string; status: string }[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const c of comments) {
    if (c.status === "draft") counts.set(c.filePath, (counts.get(c.filePath) ?? 0) + 1);
  }
  return counts;
}

export interface Size {
  width: number;
  height: number;
}

/**
 * Where a popup menu goes: at the point (or with its right edge there, `alignRight`),
 * flipped above the point if it would run off the bottom, and kept inside the window.
 */
export function menuPosition(
  at: { x: number; y: number; alignRight: boolean },
  menu: Size,
  view: Size,
): { left: number; top: number } {
  const margin = 4;
  let left = at.alignRight ? at.x - menu.width : at.x;
  let top = at.y + menu.height > view.height - margin ? at.y - menu.height : at.y;
  // Clamped to the far edge first, so a menu bigger than the window starts at its corner.
  left = Math.max(margin, Math.min(left, view.width - menu.width - margin));
  top = Math.max(margin, Math.min(top, view.height - menu.height - margin));
  return { left, top };
}

/** What a submit would do: drafts that will be sent, and outdated drafts that won't. */
export function reviewCounts(comments: { status: string; outdated: boolean }[]): {
  toSend: number;
  outdated: number;
} {
  const drafts = comments.filter((c) => c.status === "draft");
  const outdated = drafts.filter((c) => c.outdated).length;
  return { toSend: drafts.length - outdated, outdated };
}

export type CommentAction = "edit" | "delete" | "resolve";

/** What a comment card's menu offers: drafts are edited or deleted; sent ones resolved. */
export function commentActions(status: string): CommentAction[] {
  if (status === "draft") return ["edit", "delete"];
  if (status === "submitted" || status === "addressed") return ["resolve"];
  return [];
}

/**
 * How a comment reads on its thread. A sent comment the agent has answered in a turn
 * still running looks replied; it's marked replied when the turn ends.
 */
export function commentLook(c: Pick<ReviewComment, "status" | "thread">): ReturnType<typeof statusLook> {
  const answered = c.status === "submitted" && c.thread[c.thread.length - 1]?.author === "agent";
  return statusLook(answered ? "addressed" : c.status);
}

/** How a comment's status reads on its thread, and the colour that marks it. */
export function statusLook(status: string): { label: string; tone: "draft" | "sent" | "answered" | "done" } {
  switch (status) {
    case "draft":
      return { label: "Draft", tone: "draft" };
    case "submitted":
      return { label: "Waiting for reply", tone: "sent" };
    case "addressed":
      return { label: "Replied", tone: "answered" };
    case "resolved":
      return { label: "Resolved", tone: "done" };
    default:
      return { label: status, tone: "done" };
  }
}

/** "just now", "5 minutes ago", "yesterday", "3 days ago", then the date. */
export function timeAgo(iso: string, now: Date = new Date()): string {
  const then = new Date(iso);
  const seconds = Math.round((now.getTime() - then.getTime()) / 1000);
  if (Number.isNaN(seconds)) return "";
  const plural = (n: number, unit: string) => `${n} ${unit}${n === 1 ? "" : "s"} ago`;
  if (seconds < 60) return "just now";
  if (seconds < 3600) return plural(Math.floor(seconds / 60), "minute");
  if (seconds < 86400) return plural(Math.floor(seconds / 3600), "hour");
  const days = Math.floor(seconds / 86400);
  if (days === 1) return "yesterday";
  if (days < 7) return plural(days, "day");
  return then.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

/** A range as one string, for the picker's `<select>`: `all`, `uncommitted` or `commit:<sha>`. */
export function rangeKey(r: ReviewRange): string {
  return r.kind === "commit" ? `commit:${r.sha}` : r.kind;
}

export function rangeFromKey(key: string): ReviewRange {
  if (key.startsWith("commit:")) return { kind: "commit", sha: key.slice("commit:".length) };
  return key === "uncommitted" ? { kind: "uncommitted" } : { kind: "all" };
}

/**
 * The range picked, or null to go back to the default, once the branch's commits are
 * known: a picked commit that's gone (amended or rebased away) falls back to the default.
 */
export function keepRange(picked: ReviewRange | null, commits: BranchCommit[]): ReviewRange | null {
  if (picked?.kind === "commit" && !commits.some((c) => c.sha === picked.sha)) return null;
  return picked;
}

/**
 * A file's comments that are on the diff being viewed, each moved to its lines there.
 * Their own lines (`startLine`, `endLine`) are in the text they were written on, which
 * a range's diff may not show.
 */
export function onViewedLines<
  T extends { filePath: string; startLine: number; endLine: number; viewLines: [number, number] | null },
>(comments: T[], path: string | null): T[] {
  return comments.flatMap((c) =>
    c.filePath === path && c.viewLines
      ? [{ ...c, startLine: c.viewLines[0], endLine: c.viewLines[1] }]
      : [],
  );
}

/** Short for the commit a comment was written on, if any: "as of abc1234". */
export function pinnedLabel(c: { textRef: { commit: string } | null }): string | null {
  return c.textRef ? `as of ${c.textRef.commit.slice(0, 7)}` : null;
}

/** A hunk of a diff, as Monaco's `ILineChange` gives it: an end of 0 means no lines on that side. */
export interface LineChange {
  originalStartLineNumber: number;
  originalEndLineNumber: number;
  modifiedStartLineNumber: number;
  modifiedEndLineNumber: number;
}

/**
 * Where an original-side line is on the modified side, from the diff's hunks (in order):
 * a line past a hunk moves by what the hunk added or removed; a changed line keeps its
 * place in the hunk, and a removed one goes to the line before where it was.
 */
export function modifiedLine(line: number, changes: LineChange[]): number {
  let shift = 0;
  for (const c of changes) {
    const origLast = c.originalEndLineNumber || c.originalStartLineNumber;
    const modLast = c.modifiedEndLineNumber || c.modifiedStartLineNumber;
    if (c.originalEndLineNumber && line >= c.originalStartLineNumber && line <= c.originalEndLineNumber) {
      if (!c.modifiedEndLineNumber) return Math.max(c.modifiedStartLineNumber, 1);
      return Math.min(c.modifiedStartLineNumber + (line - c.originalStartLineNumber), c.modifiedEndLineNumber);
    }
    if (origLast < line) shift = modLast - origLast;
    else break;
  }
  return line + shift;
}
