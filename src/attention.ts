// The open attention items across all sessions: what needs the user next. Loaded once
// at startup and kept current from `attention-changed` events.

import { reactive } from "vue";
import { api } from "./api";
import type { AttentionItem } from "./chat/events";
import { onSessionEvent } from "./chat/store";

/** Most urgent first, then oldest first. Reactive. */
export const attention = reactive<{ items: AttentionItem[] }>({ items: [] });

function compare(a: AttentionItem, b: AttentionItem): number {
  return a.priority - b.priority || a.createdAt.localeCompare(b.createdAt);
}

/** Applies a created or resolved item to a sorted list of open items. */
export function applyAttentionChange(items: AttentionItem[], item: AttentionItem) {
  const at = items.findIndex((i) => i.id === item.id);
  if (at >= 0) items.splice(at, 1);
  if (item.resolvedAt !== null) return;
  const before = items.findIndex((i) => compare(item, i) < 0);
  items.splice(before < 0 ? items.length : before, 0, item);
}

/** Drops a removed session's items; the backend deletes them with the session. */
export function dropSession(items: AttentionItem[], sessionId: string) {
  for (let i = items.length - 1; i >= 0; i--) {
    if (items[i].sessionId === sessionId) items.splice(i, 1);
  }
}

/** Open items for one session, most urgent first. */
export function itemsFor(items: AttentionItem[], sessionId: string): AttentionItem[] {
  return items.filter((i) => i.sessionId === sessionId);
}

/**
 * Follows `attention-changed` events, then loads the current items. Changes that
 * arrive while loading are applied again on top, so none are lost. Returns a function
 * that stops following.
 */
export async function startAttention(): Promise<() => void> {
  const early: AttentionItem[] = [];
  let loaded = false;
  const stop = onSessionEvent((e) => {
    if (e.name !== "attention-changed") return;
    if (loaded) applyAttentionChange(attention.items, e.item);
    else early.push(e.item);
  });
  try {
    const items = await api.listAttention();
    attention.items = items.slice().sort(compare);
    loaded = true;
    early.forEach((item) => applyAttentionChange(attention.items, item));
  } catch (e) {
    stop();
    throw e;
  }
  return stop;
}
