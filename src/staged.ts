// The sessions project managers staged, across all repositories. Loaded at startup and
// again on each `staged-changed` event.

import { reactive } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { StagedSession } from "./types";

/** Oldest first, as the backend lists them. Reactive. */
export const staged = reactive<{ items: StagedSession[] }>({ items: [] });

let latestLoad = 0;

/** Loads the list; only the latest load may set it. */
export async function loadStaged(): Promise<void> {
  const run = ++latestLoad;
  const items = await api.listStaged();
  if (run === latestLoad) staged.items = items;
}

/** Follows changes, then loads the list. Returns a function that stops following. */
export async function startStaged(): Promise<() => void> {
  const stop = await listen("staged-changed", () => {
    loadStaged().catch((e) => console.error("could not load the staged sessions", e));
  });
  try {
    await loadStaged();
  } catch (e) {
    stop();
    throw e;
  }
  return stop;
}

/** The ones for a repository, or all of them when it's null. */
export function stagedIn(items: StagedSession[], repoId: string | null): StagedSession[] {
  return repoId === null ? items : items.filter((s) => s.repoId === repoId);
}
