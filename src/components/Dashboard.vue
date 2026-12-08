<script setup lang="ts">
import { computed } from "vue";
import type { Repository, Session } from "../types";
import type { AttentionItem } from "../events";
import { dashboardRows } from "../dashboard";
import SessionRow from "./SessionRow.vue";

const props = defineProps<{
  sessions: Session[];
  repos: Repository[];
  showRepo: boolean;
  items: AttentionItem[];
}>();
const emit = defineEmits<{
  remove: [session: Session];
  open: [session: Session];
  review: [session: Session];
}>();

const rows = computed(() => dashboardRows(props.sessions, props.items));

function repoName(id: string) {
  if (!props.showRepo) return null;
  return props.repos.find((r) => r.id === id)?.name ?? "unknown repository";
}

/** Each kind of item: its label, its colours, and whether it opens the review. */
const KINDS: Record<AttentionItem["kind"], { label: string; style: string; review?: true }> = {
  PERMISSION: { label: "Permission", style: "border-amber-300 dark:border-amber-800" },
  QUESTION: { label: "Question", style: "border-sky-300 dark:border-sky-800" },
  ERROR: { label: "Error", style: "border-red-300 text-red-700 dark:border-red-800 dark:text-red-400" },
  REVIEW_READY: { label: "Ready", style: "border-emerald-300 dark:border-emerald-800", review: true },
};

/** Ready-for-review items open the review; the rest are answered in the terminal. */
function openItem(session: Session, item: AttentionItem) {
  if (KINDS[item.kind].review) emit("review", session);
  else emit("open", session);
}
</script>

<template>
  <ul class="divide-y divide-zinc-200 py-2 dark:divide-zinc-800">
    <SessionRow
      v-for="r in rows"
      :key="r.session.id"
      :session="r.session"
      :repo-name="repoName(r.session.repoId)"
      @open="emit('open', r.session)"
      @remove="emit('remove', r.session)"
      @review="emit('review', r.session)"
    >
      <div v-if="r.items.length" class="mt-2 space-y-2">
        <button
          v-for="item in r.items"
          :key="item.id"
          class="flex w-full items-center gap-2 rounded border px-3 py-2 text-left text-sm hover:bg-black/5"
          :class="KINDS[item.kind].style"
          @click="openItem(r.session, item)"
        >
          <span class="text-xs font-semibold uppercase">{{ KINDS[item.kind].label }}</span>
          <span class="min-w-0 flex-1 truncate">{{ item.summary }}</span>
          <span class="text-xs text-zinc-500">
            {{ KINDS[item.kind].review ? "Review →" : "Terminal →" }}
          </span>
        </button>
      </div>
    </SessionRow>
  </ul>
</template>
