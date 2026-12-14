import type { Repository } from "./types";

/** Where a new project goes unless the user picks otherwise: next to the repository added last. */
export function defaultParent(repos: Repository[]): string {
  const last = [...repos].sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0];
  if (!last) return "";
  const path = last.path.replace(/[\\/]+$/, "");
  const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  if (cut < 0) return "";
  const parent = path.slice(0, cut);
  // `C:\repo`'s parent is the drive's root, `C:\`, not `C:`.
  return /^[A-Za-z]:$/.test(parent) ? `${parent}${path[cut]}` : parent;
}

/** The folder a project named `name` in `parent` will be, as the dialog shows it. */
export function projectPath(parent: string, name: string): string {
  const sep = parent.includes("/") && !parent.includes("\\") ? "/" : "\\";
  return /[\\/]$/.test(parent) ? `${parent}${name}` : `${parent}${sep}${name}`;
}
