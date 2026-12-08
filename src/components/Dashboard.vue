<script setup lang="ts">
import { computed } from "vue";
import type { Repository, Session } from "../types";
import type { AttentionItem } from "../events";
import { groupSessions } from "../dashboard";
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

const groups = computed(() => groupSessions(props.sessions, props.items));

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
  <div class="space-y-6 py-2">
    <section v-if="groups.needsYou.length">
      <h2 class="text-xs font-semibold tracking-wide text-amber-700 uppercase dark:text-amber-400">
        Needs you
      </h2>
      <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
        <SessionRow
          v-for="g in groups.needsYou"
          :key="g.session.id"
          :session="g.session"
          :repo-name="repoName(g.session.repoId)"
          @open="emit('open', g.session)"
          @remove="emit('remove', g.session)"
          @review="emit('review', g.session)"
        >
          <div class="mt-2 space-y-2">
            <button
              v-for="item in g.items"
              :key="item.id"
              class="flex w-full items-center gap-2 rounded border px-3 py-2 text-left text-sm hover:bg-black/5"
              :class="KINDS[item.kind].style"
              @click="openItem(g.session, item)"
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
    </section>

    <section v-if="groups.working.length">
      <h2 class="text-xs font-semibold tracking-wide text-zinc-500 uppercase">Working</h2>
      <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
        <SessionRow
          v-for="s in groups.working"
          :key="s.id"
          :session="s"
          :repo-name="repoName(s.repoId)"
          @open="emit('open', s)"
          @remove="emit('remove', s)"
          @review="emit('review', s)"
        />
      </ul>
    </section>

    <section v-if="groups.rest.length">
      <h2 class="text-xs font-semibold tracking-wide text-zinc-500 uppercase">Idle &amp; done</h2>
      <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
        <SessionRow
          v-for="s in groups.rest"
          :key="s.id"
          :session="s"
          :repo-name="repoName(s.repoId)"
          @open="emit('open', s)"
          @remove="emit('remove', s)"
          @review="emit('review', s)"
        />
      </ul>
    </section>
  </div>
</template>
