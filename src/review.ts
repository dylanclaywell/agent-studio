// The Review view (design doc §5.5): pure helpers, tested without the app.

import type { ChangedFile } from "./types";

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
