// The Run button and its commands editor (backlog #22). The backend validates and stores
// the commands; these are the bits of UI logic worth testing on their own.
import type { RunCommand } from "./types";

export function blankCommand(): RunCommand {
  return { name: "", folder: "", command: "" };
}

/** The list with the item at `index` moved one place up (-1) or down (+1); unchanged at
 *  either end. */
export function moved<T>(list: T[], index: number, by: -1 | 1): T[] {
  const to = index + by;
  if (index < 0 || index >= list.length || to < 0 || to >= list.length) return list;
  const next = [...list];
  [next[index], next[to]] = [next[to], next[index]];
  return next;
}

/** Rows the user left completely empty, which Save drops rather than refuses. */
export function withoutBlankRows(list: RunCommand[]): RunCommand[] {
  return list.filter((c) => c.name.trim() || c.folder.trim() || c.command.trim());
}

/** The Run button's tooltip: what it will start, or that there's nothing yet. */
export function runButtonTitle(commands: RunCommand[], folderName: string): string {
  if (!commands.length) return "No run commands yet: set them up with Run commands on the repository's page";
  const lines = commands.map((c) => `${c.name}: ${c.command}${c.folder ? ` (in ${c.folder})` : ""}`);
  return [`Start in Windows Terminal, one tab each, in the ${folderName}:`, ...lines].join("\n");
}

/** A folder chosen with the picker, relative to the repository root ("" for the root
 *  itself, "/" separators), or null when it is outside the repository. Windows paths
 *  compare case-insensitively. */
export function relativeFolder(root: string, picked: string): string | null {
  const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "");
  const r = norm(root);
  const p = norm(picked);
  if (p.toLowerCase() === r.toLowerCase()) return "";
  if (!p.toLowerCase().startsWith(r.toLowerCase() + "/")) return null;
  return p.slice(r.length + 1);
}
