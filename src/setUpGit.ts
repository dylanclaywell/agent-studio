import type { FolderState } from "./types";

/** Whether a picked folder needs git set up before it can be added. */
export function needsSetUp(folder: FolderState): boolean {
  return folder.kind !== "ready";
}

/** A short list of a folder's entries for the set-up dialog: the first few, then a count. */
export function listEntries(entries: string[], shown = 6): string {
  if (entries.length <= shown) return entries.join(", ");
  return `${entries.slice(0, shown).join(", ")} and ${entries.length - shown} more`;
}
